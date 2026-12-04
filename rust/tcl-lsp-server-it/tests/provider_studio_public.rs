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
use std::{fs, time::SystemTime};
use support::Session;

async fn studio(session: &mut Session, arguments: Value) -> Value {
    let response = session
        .request(
            "workspace/executeCommand",
            json!({"command":"tcl-lsp.studioSource","arguments":[arguments]}),
        )
        .await;
    assert!(response.get("error").is_none(), "{response}");
    response["result"].clone()
}

#[tokio::test]
async fn active_saved_source_retires_without_deleting_and_restart_stays_closed() {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-studio-public-{}-{stamp}",
        std::process::id()
    ));
    let dir = root.join(".tcl-lsp/.spec-studio/panel");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("active.tclspec");
    let source = "speclib studio_live 1 {command studio_live_command {arity 0}}";
    fs::write(&path, source).unwrap();
    let uri = format!("file://{}", path.display());
    let mut session = Session::start().await;
    session.notify("workspace/didChangeWorkspaceFolders", json!({"event":{"added":[{"uri":format!("file://{}",root.display()),"name":"studio"}],"removed":[]}})).await;
    let acquired = studio(&mut session, json!({"operation":"acquire","uri":uri})).await;
    assert_eq!(acquired["accepted"], true, "{acquired}");
    let lease = acquired["lease"].clone();
    let stale = studio(
        &mut session,
        json!({"operation":"publish","uri":uri,"lease":lease,"revision":1,"source":"unwritten"}),
    )
    .await;
    assert_eq!(stale["accepted"], false, "{stale}");
    let published = studio(
        &mut session,
        json!({"operation":"publish","uri":uri,"lease":lease,"revision":1,"source":source}),
    )
    .await;
    assert_eq!(published["accepted"], true, "{published}");
    let retired = studio(
        &mut session,
        json!({"operation":"retire","uri":uri,"lease":lease}),
    )
    .await;
    assert_eq!(retired["accepted"], true, "{retired}");
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let after = studio(
        &mut session,
        json!({"operation":"publish","uri":uri,"lease":lease,"revision":2,"source":source}),
    )
    .await;
    assert_eq!(after["accepted"], false, "{after}");
    session.stop().await;
    fs::remove_dir_all(root).ok();
}
