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
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use serde_json::{Value, json};
use support::Session;

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

async fn add_folder(session: &mut Session, uri: &str) {
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": uri, "name": "source-publication"}], "removed": []}}),
        )
        .await;
}

async fn symbols(session: &mut Session, query: &str) -> Vec<Value> {
    request(session, "workspace/symbol", json!({"query": query}))
        .await
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn has_symbol(rows: &[Value], name: &str) -> bool {
    rows.iter().any(|row| row["name"] == name)
}

fn temp_directory(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "tcl-lsp-source-publication-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ))
}

fn path_uri(path: &std::path::Path) -> String {
    format!("file://{}", path.to_str().expect("UTF-8 temp path"))
}

async fn wait_for_symbol(session: &mut Session, query: &str, expected: &str) -> Vec<Value> {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let rows = symbols(session, query).await;
            if has_symbol(&rows, expected) {
                return rows;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("workspace symbol publication deadline")
}

#[tokio::test]
async fn live_open_change_close_remains_serviceable_at_the_lsp_boundary() {
    let mut session = Session::start().await;
    let first = "file:///source-publication/live.tcl";
    let other = "file:///source-publication/other.tcl";
    session
        .open(other, "proc unrelated {} {}\n", "tcl8.6")
        .await;
    session.open(first, "proc first {} {}\n", "tcl8.6").await;
    session.change(first, "proc second {} {}\n", 2).await;
    let current = wait_for_symbol(&mut session, "second", "second").await;
    assert!(has_symbol(&current, "second"), "{current:?}");
    let still_serviceable = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": other}}),
    )
    .await;
    assert!(
        still_serviceable
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "unrelated")
    );
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": first}}),
        )
        .await;
    let gone = symbols(&mut session, "second").await;
    assert!(
        !gone.iter().any(|row| row["location"]["uri"] == first),
        "{gone:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn reopening_a_document_replaces_semantic_token_results() {
    let mut session = Session::start().await;
    let uri = "file:///source-publication/reopen.tcl";
    session.open(uri, "proc oldName {} {}\n", "tcl8.6").await;
    let before = request(
        &mut session,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    session
        .change(uri, "proc newName {} { return value }\n", 2)
        .await;
    let changed = request(
        &mut session,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert_ne!(before["data"], changed["data"], "{before} vs {changed}");
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri}}),
        )
        .await;
    session.open(uri, "proc reopened {} {}\n", "tcl8.6").await;
    let reopened = request(
        &mut session,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert_ne!(changed["data"], reopened["data"], "{changed} vs {reopened}");
    session.stop().await;
}

#[tokio::test]
async fn workspace_index_tracks_current_live_revision_and_factory_analysis() {
    let mut session = Session::start().await;
    let proc_uri = "file:///source-publication/revision.tcl";
    session
        .open(proc_uri, "proc before {} {}\n", "tcl9.0")
        .await;
    session.change(proc_uri, "proc current {} {}\n", 2).await;
    let rows = wait_for_symbol(&mut session, "current", "current").await;
    assert!(!has_symbol(&rows, "before"), "{rows:?}");

    let factory_uri = "file:///source-publication/factory.tcl";
    let consumer_uri = "file:///source-publication/consumer.tcl";
    let factory = concat!(
        "oo::class create ::tk::MegawidgetClass {}\n",
        "oo::class create ::tk::Megawidget {\n",
        "    superclass oo::class\n",
        "    self method create {name superclasses body} {\n",
        "        next $name [list superclass ::tk::MegawidgetClass {*}$superclasses]\\;$body\n",
        "    }\n",
        "}\n",
    );
    session.open(factory_uri, factory, "tcl9.0").await;
    session
        .open(
            consumer_uri,
            "::tk::Megawidget create IconList FocusableWidget { method GetSpecs {} { return iconlist } }\n",
            "tcl9.0",
        )
        .await;
    let rows = wait_for_symbol(&mut session, "IconList", "IconList").await;
    assert!(
        rows.iter()
            .any(|row| row["name"] == "IconList" && row["location"]["uri"] == consumer_uri),
        "{rows:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn watched_disk_publication_updates_workspace_symbols_in_order() {
    let directory = temp_directory("disk-order");
    std::fs::create_dir_all(&directory).expect("create fixture directory");
    let path = directory.join("library.tcl");
    std::fs::write(&path, "proc diskFirst {} {}\n").expect("write first version");
    let uri = path_uri(&path);
    let folder = format!("{}/", path_uri(&directory));

    let mut session = Session::start().await;
    add_folder(&mut session, &folder).await;
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri, "type": 1}]}),
        )
        .await;
    let first = wait_for_symbol(&mut session, "diskFirst", "diskFirst").await;
    assert!(has_symbol(&first, "diskFirst"), "{first:?}");

    std::fs::write(&path, "proc diskLatest {} {}\n").expect("write replacement");
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri, "type": 2}]}),
        )
        .await;
    let latest = wait_for_symbol(&mut session, "diskLatest", "diskLatest").await;
    assert!(!has_symbol(&latest, "diskFirst"), "{latest:?}");
    session.stop().await;
    std::fs::remove_dir_all(directory).ok();
}

#[tokio::test]
async fn disk_reindex_does_not_replace_a_current_open_buffer() {
    let directory = temp_directory("live-wins");
    std::fs::create_dir_all(&directory).expect("create fixture directory");
    let path = directory.join("live.tcl");
    std::fs::write(&path, "proc diskVersion {} {}\n").expect("write disk version");
    let uri = path_uri(&path);
    let folder = format!("{}/", path_uri(&directory));

    let mut session = Session::start().await;
    add_folder(&mut session, &folder).await;
    session
        .open(&uri, "proc liveVersion {} {}\n", "tcl8.6")
        .await;
    std::fs::write(&path, "proc laterDiskVersion {} {}\n").expect("replace disk version");
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri, "type": 2}]}),
        )
        .await;
    let rows = wait_for_symbol(&mut session, "liveVersion", "liveVersion").await;
    assert!(!has_symbol(&rows, "laterDiskVersion"), "{rows:?}");
    session.stop().await;
    std::fs::remove_dir_all(directory).ok();
}

#[tokio::test]
async fn superseding_live_edits_publish_only_the_current_symbols() {
    let mut session = Session::start().await;
    let uri = "file:///source-publication/superseded.tcl";
    session.open(uri, "proc initial {} {}\n", "tcl9.0").await;
    session.change(uri, "proc intermediate {} {}\n", 2).await;
    session.change(uri, "proc final {} {}\n", 3).await;
    let rows = wait_for_symbol(&mut session, "final", "final").await;
    assert!(!has_symbol(&rows, "initial"), "{rows:?}");
    assert!(!has_symbol(&rows, "intermediate"), "{rows:?}");
    session.stop().await;
}

#[tokio::test]
async fn publication_of_one_document_leaves_other_document_requests_available() {
    let mut session = Session::start().await;
    let publishing = "file:///source-publication/publishing.tcl";
    let bystander = "file:///source-publication/bystander.tcl";
    session
        .open(bystander, "proc bystander {} { return ok }\n", "tcl8.6")
        .await;
    session
        .open(publishing, "proc before {} {}\n", "tcl8.6")
        .await;
    session.change(publishing, "proc after {} {}\n", 2).await;
    let symbols = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": bystander}}),
    )
    .await;
    assert!(
        symbols
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "bystander")
    );
    let published = wait_for_symbol(&mut session, "after", "after").await;
    assert!(has_symbol(&published, "after"), "{published:?}");
    session.stop().await;
}
