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

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde_json::{Value, json};
use support::Session;

fn scratch_dir(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "tcl-lsp-library-index-{label}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("create temporary workspace");
    path
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

async fn add_workspace_folder(session: &mut Session, root: &Path) {
    let sentinel = root.join("scan-sentinel.tcl");
    fs::write(&sentinel, "proc library_scan_sentinel {} {}\n").unwrap();
    let sentinel_uri = file_uri(&sentinel);
    let uri = file_uri(root);
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": uri, "name": "library-indexing"}], "removed": []}}),
        )
        .await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let result = request(
            session,
            "workspace/symbol",
            json!({"query": "library_scan_sentinel"}),
        )
        .await;
        if result.as_array().is_some_and(|items| {
            items.iter().any(|item| {
                item["name"] == "library_scan_sentinel" && item["location"]["uri"] == sentinel_uri
            })
        }) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "workspace scan did not finish: {result}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn configure_library_paths(session: &mut Session, paths: &[PathBuf]) {
    let paths = paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"tclLsp": {"libraryPaths": paths}}}),
        )
        .await;
    session
        .wait_for_message("configuration reload", |message| {
            message["method"] == "workspace/foldingRange/refresh"
        })
        .await;
}

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

fn write_shadow_fixture(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let library = root.join("lib");
    fs::create_dir_all(&library).unwrap();
    let library_file = library.join("commands.tcl");
    fs::write(&library_file, "proc Rbc_ActiveLegend {} {}\n").unwrap();
    fs::write(
        library.join("tclIndex"),
        "# Tcl autoload index file, version 2.0\nset auto_index(Rbc_ActiveLegend) [list source [file join $dir commands.tcl]]\n",
    )
    .unwrap();
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    (project, library, library_file)
}

#[tokio::test]
async fn a_workspace_definition_shadows_a_configured_autoload() {
    let root = scratch_dir("autoload-shadow");
    let (project, library, library_file) = write_shadow_fixture(&root);
    let workspace_provider = project.join("provider.tcl");
    let workspace_uri = file_uri(&workspace_provider);
    let library_uri = file_uri(&library_file);
    let app_uri = file_uri(&project.join("app.tcl"));

    let mut session = Session::start().await;
    add_workspace_folder(&mut session, &project).await;
    configure_library_paths(&mut session, &[library]).await;
    session.open(&app_uri, "Rbc_ActiveLegend\n", "tcl8.6").await;
    assert_definition(&mut session, &app_uri, 0, &library_uri).await;

    fs::write(&workspace_provider, "proc Rbc_ActiveLegend {} {}\n").unwrap();
    session
        .change(&app_uri, "source provider.tcl\nRbc_ActiveLegend\n", 2)
        .await;
    assert_definition(&mut session, &app_uri, 1, &workspace_uri).await;

    session.stop().await;
    fs::remove_dir_all(root).ok();
}

async fn assert_definition(session: &mut Session, caller: &str, line: u32, provider: &str) {
    let result = request(
        session,
        "textDocument/definition",
        json!({
            "textDocument": {"uri": caller},
            "position": {"line": line, "character": 4}
        }),
    )
    .await;
    let locations = result
        .as_array()
        .unwrap_or_else(|| panic!("expected definition at {provider}: {result}"));
    assert_eq!(locations.len(), 1, "{result}");
    assert_eq!(locations[0]["uri"], provider, "{result}");
}
