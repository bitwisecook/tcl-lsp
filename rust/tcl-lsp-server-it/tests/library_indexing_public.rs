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

static TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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

fn auto_path_source(paths: &[PathBuf], body: &str) -> String {
    let paths = paths
        .iter()
        .map(|path| path.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    format!("set auto_path {{{paths}}}\n{body}")
}

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

async fn definition(session: &mut Session, uri: &str, line: u32, character: u32) -> Vec<Value> {
    let response = request(
        session,
        "textDocument/definition",
        json!({
            "textDocument": {"uri": uri},
            "position": {"line": line, "character": character}
        }),
    )
    .await;
    match response {
        Value::Array(locations) => locations,
        Value::Object(_) => vec![response],
        _ => Vec::new(),
    }
}

fn target_uri(locations: &[Value]) -> Option<&str> {
    locations.first().and_then(|location| {
        location["uri"]
            .as_str()
            .or_else(|| location["targetUri"].as_str())
    })
}

fn write_widget_release(root: &Path, directory: &str, version: &str) -> PathBuf {
    let lib = root.join(directory);
    fs::create_dir_all(&lib).expect("create package directory");
    fs::write(
        lib.join("pkgIndex.tcl"),
        format!("package ifneeded widget {version} [list source [file join $dir widget.tcl]]\n"),
    )
    .expect("write package index");
    fs::write(
        lib.join("widget.tcl"),
        format!(
            "package provide widget {version}\nproc ::widget::init {{}} {{return {version}}}\n"
        ),
    )
    .expect("write package implementation");
    lib
}

#[tokio::test]
async fn a_versioned_require_indexes_the_release_it_asks_for() {
    let _guard = TEST_LOCK.lock().await;
    let root = scratch_dir("minimum-release");
    let older = write_widget_release(&root, "v1", "1.5");
    let newer = write_widget_release(&root, "v2", "2.3");
    let examples = root.join("examples");
    fs::create_dir_all(&examples).unwrap();
    let source = auto_path_source(
        &[older, newer.clone()],
        "package require widget 2.0\n::widget::init\n",
    );
    let path = examples.join("caller.tcl");
    fs::write(&path, &source).unwrap();
    let uri = file_uri(&path);

    let mut session = Session::start().await;
    add_workspace_folder(&mut session, &examples).await;
    session.open(&uri, &source, "tcl8.6").await;

    let locations = definition(&mut session, &uri, 2, 4).await;
    assert_eq!(locations.len(), 1, "{locations:?}");
    assert_eq!(
        target_uri(&locations),
        Some(file_uri(&newer.join("widget.tcl")).as_str())
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn package_release_definitions_follow_tcl_version_selection_for_each_caller() {
    let _guard = TEST_LOCK.lock().await;
    let root = scratch_dir("release-selection");
    write_widget_release(&root, "v15", "1.5");
    write_widget_release(&root, "v20", "2.0");
    write_widget_release(&root, "v23", "2.3");
    let examples = root.join("examples");
    fs::create_dir_all(&examples).unwrap();
    let cases = [
        ("latest", "package require widget", "v23"),
        ("minimum", "package require widget 2.0", "v23"),
        ("exact", "package require -exact widget 2.0", "v20"),
        ("lower", "package require widget 1.2", "v15"),
    ]
    .into_iter()
    .map(|(name, requirement, expected)| {
        let path = examples.join(format!("{name}.tcl"));
        let uri = file_uri(&path);
        let source = format!(
            "lappend auto_path [file dirname [file dirname [info script]]]
{requirement}
puts [::widget::init]
"
        );
        fs::write(&path, &source).unwrap();
        (requirement, expected, uri, source)
    })
    .collect::<Vec<_>>();
    let mut session = Session::start().await;
    add_workspace_folder(&mut session, &examples).await;

    for (requirement, expected, uri, source) in cases {
        session.open(&uri, &source, "tcl8.6").await;
        let locations = definition(&mut session, &uri, 2, 12).await;
        assert_eq!(locations.len(), 1, "{requirement}: {locations:?}");
        let target = target_uri(&locations).expect("definition target URI");
        assert!(
            target.contains(&format!("/{expected}/widget.tcl")),
            "{target}"
        );
    }
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn autoload_library_definitions_references_and_rename_cross_lsp_boundary() {
    let _guard = TEST_LOCK.lock().await;
    let root = scratch_dir("autoload-queries");
    let library = root.join("lib");
    fs::create_dir_all(&library).unwrap();
    let library_file = library.join("graph.tcl");
    fs::write(
        &library_file,
        "proc Rbc_ActiveLegend {graph} {}\nproc Rbc_Wire {} {Rbc_ActiveLegend .g}\n",
    )
    .unwrap();
    fs::write(
        library.join("tclIndex"),
        "# Tcl autoload index file, version 2.0\nset auto_index(Rbc_ActiveLegend) [list source [file join $dir graph.tcl]]\nset auto_index(Rbc_Wire) [list source [file join $dir graph.tcl]]\n",
    )
    .unwrap();
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let app_file = project.join("app.tcl");
    let app_uri = file_uri(&app_file);
    let library_uri = file_uri(&library_file);
    let app_source = auto_path_source(std::slice::from_ref(&library), "Rbc_ActiveLegend .g\n");
    fs::write(&app_file, &app_source).unwrap();
    let mut session = Session::start().await;
    add_workspace_folder(&mut session, &project).await;
    session.open(&app_uri, &app_source, "tcl8.6").await;

    let locations = definition(&mut session, &app_uri, 1, 4).await;
    assert_eq!(locations.len(), 1, "definition: {locations:?}");
    assert_eq!(target_uri(&locations), Some(library_uri.as_str()));

    let references = request(
        &mut session,
        "textDocument/references",
        json!({
            "textDocument": {"uri": app_uri},
            "position": {"line": 1, "character": 4},
            "context": {"includeDeclaration": true}
        }),
    )
    .await;
    let references = references.as_array().expect("reference locations");
    assert!(
        references
            .iter()
            .filter(|location| location["uri"] == library_uri)
            .count()
            >= 2,
        "library declaration and internal call are referenced: {references:?}"
    );

    let renamed = request(
        &mut session,
        "textDocument/rename",
        json!({
            "textDocument": {"uri": app_uri},
            "position": {"line": 1, "character": 4},
            "newName": "Rbc_Shiny"
        }),
    )
    .await;
    let edits = renamed
        .pointer("/changes")
        .and_then(|changes| changes.get(&library_uri))
        .and_then(Value::as_array)
        .expect("library rename edits");
    assert_eq!(edits.len(), 2, "declaration and internal call: {edits:?}");
    session.stop().await;
    fs::remove_dir_all(root).ok();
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
async fn bare_autoload_head_repeatedly_reaches_a_closed_library_definition() {
    let _guard = TEST_LOCK.lock().await;
    let root = scratch_dir("bare-autoload");
    let (project, library, library_file) = write_shadow_fixture(&root);
    let app_uri = file_uri(&project.join("app.tcl"));
    let library_uri = file_uri(&library_file);

    let mut session = Session::start().await;
    add_workspace_folder(&mut session, &project).await;
    configure_library_paths(&mut session, &[library]).await;
    session.open(&app_uri, "Rbc_ActiveLegend\n", "tcl8.6").await;

    for _ in 0..3 {
        let locations = definition(&mut session, &app_uri, 0, 4).await;
        assert_eq!(locations.len(), 1, "{locations:?}");
        assert_eq!(target_uri(&locations), Some(library_uri.as_str()));
        assert_eq!(locations[0]["range"]["start"]["line"], 0);
    }

    session.stop().await;
    fs::remove_dir_all(root).ok();
}
