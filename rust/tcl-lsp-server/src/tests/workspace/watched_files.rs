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

//! Watched-file batches and their effect on closed files and the index.

use tcl_lsp_workspace::watched_files::partition_watched_file_changes;

use super::*;

#[test]
fn is_config_file_recognises_project_and_user_config() {
    let config_changed = |uri: &str| {
        partition_watched_file_changes(vec![FileEvent {
            uri: Uri::from_str(uri).unwrap(),
            typ: FileChangeType::CHANGED,
        }])
        .config_changed
    };
    assert!(config_changed("file:///ws/.tcl-lsp.ini"));
    assert!(config_changed("file:///home/me/.config/tcl-lsp/config.ini"));
    assert!(!config_changed("file:///ws/foo.tcl"));
    assert!(!config_changed("file:///ws/settings.ini"));
}

/// Deleting a closed, badged file on disk clears its badge.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watched_delete_clears_closed_file_badge() {
    let root = unique_scratch_dir("watched-delete");
    let on_disk = root.join("warn.tcl");
    std::fs::write(&on_disk, "proc foo {} { set y 1 }\n").unwrap();
    let backend = test_backend();
    let uri = crate::canonical_file_uri(&on_disk).unwrap();
    backend
        .db_set_source(&uri, "proc foo {} { set y 1 }\n", "tcl8.6".to_owned())
        .await
        .unwrap();
    backend.pull_diag_cache.lock().await.insert(
        uri.clone(),
        PullDiagEntry {
            currency: None,
            result_id: next_pull_diag_result_id(),
            revision: u64::MAX,
            diagnostics: vec![tower_lsp_server::ls_types::Diagnostic::default()],
        },
    );
    std::fs::remove_file(&on_disk).unwrap();

    backend
        .did_change_watched_files(DidChangeWatchedFilesParams {
            changes: vec![tower_lsp_server::ls_types::FileEvent {
                uri: uri.clone(),
                typ: FileChangeType::DELETED,
            }],
        })
        .await;

    assert!(
        !backend.pull_diag_cache.lock().await.contains_key(&uri),
        "deleting a closed file must clear its badge",
    );
    std::fs::remove_dir_all(&root).ok();
}

/// The registration the server actually sends: the case-folded source glob
/// plus the project config file, all three change kinds.
#[test]
fn watcher_registration_covers_sources_and_project_config() {
    let opts = DidChangeWatchedFilesRegistrationOptions {
        watchers: vec![
            FileSystemWatcher {
                glob_pattern: GlobPattern::String(tcl_source_watch_glob()),
                kind: Some(WatchKind::Create | WatchKind::Change | WatchKind::Delete),
            },
            FileSystemWatcher {
                glob_pattern: GlobPattern::String(PROJECT_CONFIG_GLOB.to_owned()),
                kind: Some(WatchKind::Create | WatchKind::Change | WatchKind::Delete),
            },
        ],
    };
    let json = serde_json::to_value(&opts).expect("registration serialises");
    let watchers = json["watchers"].as_array().expect("watchers array");
    assert_eq!(watchers.len(), 2, "{json}");
    assert!(
        watchers[0]["globPattern"]
            .as_str()
            .is_some_and(|g| g.contains("[tT][cC][lL]")),
        "{json}",
    );
    assert_eq!(watchers[1]["globPattern"], PROJECT_CONFIG_GLOB);
    // `.tcl-lsp.ini` is what the config live-reload branch recognises.
    assert!(
        partition_watched_file_changes(vec![FileEvent {
            uri: "file:///w/.tcl-lsp.ini".parse().unwrap(),
            typ: FileChangeType::CHANGED,
        }])
        .config_changed
    );
}
