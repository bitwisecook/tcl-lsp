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
use std::{fs, path::Path, time::SystemTime};
use support::Session;

fn uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

#[tokio::test]
async fn definition_resolves_through_a_document_auto_path_package() {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-project-package-{}-{stamp}",
        std::process::id()
    ));
    let examples = root.join("examples");
    fs::create_dir_all(&examples).unwrap();
    fs::write(
        root.join("pkgIndex.tcl"),
        "package ifneeded mypix 1.0 [list apply {dir {source [file join $dir mypix.tcl]}} $dir]\n",
    )
    .unwrap();
    fs::write(
        root.join("mypix.tcl"),
        "package provide mypix 1.0\nproc ::mypix::readImage {path} { return \"loaded:$path\" }\n",
    )
    .unwrap();
    let source = "lappend auto_path [file dirname [file dirname [info script]]]\npackage require mypix\nputs [::mypix::readImage foo.png]\n";
    let path = examples.join("user.tcl");
    fs::write(&path, source).unwrap();
    let document = uri(&path);
    let mut session = Session::start().await;
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event":{"added":[{"uri":uri(&examples),"name":"examples"}],"removed":[]}}),
        )
        .await;
    session
        .wait_for_message("workspace folder scan", |message| {
            message.get("method").and_then(Value::as_str) == Some("window/logMessage")
                && message
                    .pointer("/params/message")
                    .and_then(Value::as_str)
                    .is_some_and(|text| {
                        text.contains("workspace_folders_scan") && text.contains("roots=1, files=1")
                    })
        })
        .await;
    session.open(&document, source, "tcl8.6").await;
    let response = session
        .request(
            "textDocument/definition",
            json!({"textDocument":{"uri":document},"position":{"line":2,"character":16}}),
        )
        .await;
    assert!(response.get("error").is_none(), "{response}");
    let result = &response["result"];
    let location = match result {
        Value::Array(rows) => {
            assert_eq!(rows.len(), 1, "{response}");
            &rows[0]
        }
        Value::Object(_) => result,
        _ => panic!("missing definition: {response}"),
    };
    assert!(
        location["uri"].as_str().unwrap().ends_with("/mypix.tcl"),
        "{response}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}
