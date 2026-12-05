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
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use support::Session;
use tcl_lsp_server_it::readonly_reports_support as support;

fn install_surfaces() {
    support::install_surfaces();
}
fn directory() -> std::path::PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "tcl-lsp-watched-public-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}
fn uri(path: &std::path::Path) -> String {
    format!("file://{}", path.to_str().unwrap())
}
async fn symbols(session: &mut Session, name: &str) -> Vec<Value> {
    let result = session
        .request("workspace/symbol", json!({"query":name}))
        .await;
    assert!(result.get("error").is_none(), "{result}");
    result["result"].as_array().cloned().unwrap_or_default()
}
async fn wait_symbols(session: &mut Session, names: &[(&str, bool)]) {
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            let mut ok = true;
            for (name, expected) in names {
                let rows = symbols(session, name).await;
                let exists = rows.iter().any(|row| row["name"] == *name);
                ok &= exists == *expected;
            }
            if ok {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("workspace symbols deadline");
}
async fn add_folder(session: &mut Session, path: &std::path::Path) {
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event":{"added":[{"uri":uri(path),"name":"watched"}],"removed":[]}}),
        )
        .await;
}
#[tokio::test]
async fn watched_files_batch_applies_created_changed_and_deleted_together() {
    install_surfaces();
    let root = directory();
    let created = root.join("created.tcl");
    let changed = root.join("changed.tcl");
    let deleted = root.join("deleted.tcl");
    std::fs::write(&changed, "proc old_changed_proc {} {}\n").unwrap();
    std::fs::write(&deleted, "proc deleted_proc {} {}\n").unwrap();
    let mut session = Session::start().await;
    add_folder(&mut session, &root).await;
    wait_symbols(
        &mut session,
        &[("old_changed_proc", true), ("deleted_proc", true)],
    )
    .await;
    std::fs::write(&created, "proc created_proc {} {}\n").unwrap();
    std::fs::write(&changed, "proc changed_proc {} {}\n").unwrap();
    std::fs::remove_file(&deleted).unwrap();
    session.notify("workspace/didChangeWatchedFiles", json!({"changes":[{"uri":uri(&created),"type":1},{"uri":uri(&changed),"type":2},{"uri":uri(&deleted),"type":3}]})).await;
    wait_symbols(
        &mut session,
        &[
            ("created_proc", true),
            ("changed_proc", true),
            ("old_changed_proc", false),
            ("deleted_proc", false),
        ],
    )
    .await;
    std::fs::remove_dir_all(root).ok();
}
#[tokio::test]
async fn watched_files_deletion_drops_index_entry() {
    install_surfaces();
    let root = directory();
    let path = root.join("gone.tcl");
    std::fs::write(&path, "proc gone {} {}\n").unwrap();
    let mut session = Session::start().await;
    add_folder(&mut session, &root).await;
    wait_symbols(&mut session, &[("gone", true)]).await;
    std::fs::remove_file(&path).unwrap();
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes":[{"uri":uri(&path),"type":3}]}),
        )
        .await;
    wait_symbols(&mut session, &[("gone", false)]).await;
    std::fs::remove_dir_all(root).ok();
}
