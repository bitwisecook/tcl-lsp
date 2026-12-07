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

use serde_json::{Value, json};
use tower_lsp_server::ls_types::Uri;

use crate::Backend;

impl Backend {
    pub(super) async fn report_index(&self, uri: &Uri) -> Value {
        let (diagnostics, restored_for_revision) = {
            let documents = self.documents.lock("report_index").await;
            if let Some(doc) = documents.get(uri) {
                let cache = self.pull_diag_cache.lock().await;
                let diagnostics = cache
                    .get(uri)
                    .filter(|entry| entry.revision == doc.revision)
                    .map(|entry| {
                        if entry.restored_from_index {
                            "savedIndex"
                        } else {
                            "liveSession"
                        }
                    });
                #[cfg(not(target_family = "wasm"))]
                let restored = Some(doc.diagnostic_replay == crate::DiagnosticReplay::Committed);
                #[cfg(target_family = "wasm")]
                let restored = None::<bool>;
                (diagnostics, restored)
            } else {
                (None, None)
            }
        };
        #[cfg(not(target_family = "wasm"))]
        {
            self.report_native_index(uri, diagnostics, restored_for_revision)
                .await
        }
        #[cfg(target_family = "wasm")]
        {
            json!({
                "supported": false,
                "enabled": false,
                "diagnosticsOrigin": diagnostics,
                "restoredDiagnosticsForRevision": restored_for_revision,
            })
        }
    }

    #[cfg(not(target_family = "wasm"))]
    async fn report_native_index(
        &self,
        uri: &Uri,
        diagnostics: Option<&str>,
        restored_for_revision: Option<bool>,
    ) -> Value {
        use tcl_lsp_core::workspace_index::persistence;

        let configured = self.workspace_scan_persist_index.lock().await.is_some();
        let disabled = persistence::disabled();
        let active = self
            .workspace_index_cache
            .lock()
            .await
            .as_ref()
            .filter(|cache| cache.is_enabled())
            .cloned();
        let (last_scan, saved) = if let Some(cache) = active.filter(|_| configured && !disabled) {
            let last_scan = cache.scan_report();
            let path = cache.database_path().to_owned();
            let key = (cache.covers(uri) && uri.to_file_path().is_some())
                .then(|| uri.as_str().to_owned());
            let saved = crate::rt::spawn_blocking(move || saved_workspace(&path, key.as_deref()))
                .await
                .unwrap_or(Value::Null);
            (last_scan, saved)
        } else {
            (Value::Null, Value::Null)
        };
        json!({
            "supported": true,
            "configured": configured,
            "enabled": configured && !disabled,
            "disabledByEnvironment": disabled,
            "limits": self.cache_limits(),
            "activity": self.index_session_activity(),
            "lastScan": last_scan,
            "savedWorkspace": saved,
            "diagnosticsOrigin": diagnostics,
            "restoredDiagnosticsForRevision": restored_for_revision,
        })
    }
}

#[cfg(not(target_family = "wasm"))]
fn saved_workspace(path: &std::path::Path, key: Option<&str>) -> Value {
    use tcl_lsp_core::workspace_index::persistence::{self, IndexReader, inspection};

    // Use the cache reader's recovery naming. The reporter uses a read-only
    // open even if the active scan was authorised to repair an interruption.
    let reader = IndexReader::open(path).ok();
    let path = reader.as_ref().map_or(path, IndexReader::path);
    let Ok(summary) = persistence::summarize(path) else {
        return json!({"metadataReadable": false});
    };
    let document = key.filter(|_| reader.is_some()).map(|key| {
        let artifacts = crate::document_artifact_keys(key);
        let saved = inspection::present_artifacts(path, &artifacts).ok();
        let file =
            inspection::present_files(path, &std::collections::BTreeSet::from([key.to_owned()]))
                .ok()
                .map(|keys| keys.contains(key));
        json!({
            "fileRow": file,
            "diagnosticsArtifact": saved.as_ref().and_then(|artifacts| artifacts.first()),
            "openTabArtifact": saved.as_ref().and_then(|artifacts| artifacts.get(1)),
        })
    });
    let producer = &summary["producer"];
    // Inventory and provenance are useful without serialising paths, rows,
    // source manifests or metadata about other projects in the cache.
    json!({
        "metadataReadable": true,
        "formatVersion": summary["formatVersion"],
        "schema": summary["schema"],
        "dropEpoch": summary["dropEpoch"],
        "files": summary["files"],
        "artifacts": summary["artifacts"],
        "bytes": summary["bytes"],
        "producer": producer.is_object().then(|| json!({
            "program": producer["program"],
            "version": producer["version"],
            "gitCommit": producer["gitCommit"],
            "buildId": producer["buildId"],
            "profile": producer["profile"],
            "target": producer["target"],
            "platform": producer["platform"],
        })),
        "document": document,
    })
}
