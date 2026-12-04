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

//! Pack report snapshots and validation of the settled configuration.

use tcl_lsp_workspace::pack_configuration::{loaded_pack_rows, pack_file_extension_rows};

use crate::Backend;

impl Backend {
    /// Report the configured paths and project both row sets from one pack snapshot.
    pub(in super::super) async fn spec_pack_report(
        &self,
    ) -> (Vec<String>, Vec<serde_json::Value>, Vec<serde_json::Value>) {
        let configured = self.spec_pack_paths.lock().await.clone();
        let loaded = self.spec_packs().await;
        let extensions = pack_file_extension_rows(&loaded);
        let report = loaded_pack_rows(&loaded);
        (configured, report, extensions)
    }

    /// Reborrow one actual configured discovery after its provider has settled.
    pub(in super::super) async fn spec_pack_configuration_report(
        &self,
    ) -> Option<serde_json::Value> {
        let reload = self.spec_pack_reload.try_lock().ok()?;
        let publication = reload.as_ref()?;
        let _inputs = self.session.database.analyser_inputs_gate.read().await;
        let current_options = self.spec_pack_discovery().await;
        let studio = self.studio_sources.lock().await;
        if !studio.matches_snapshot(&publication.studio_snapshot)
            || studio.has_unpublished_changes()
        {
            return None;
        }
        let published = self.session.packs.published.lock().await;
        if !publication.matches_installed(&current_options, &published) {
            return None;
        }
        let config = *self.session.database.db_config.lock().await;
        let db = self.session.database.db.lock().await;
        if config.spec_pack_key(&*db) != published.packs.key {
            return None;
        }
        if !publication.overlays_current() {
            return None;
        }
        let retained_paths = publication.loader_inputs.retained_paths();
        let ordinary_paths = retained_paths
            .iter()
            .filter(|path| !publication.studio_snapshot.supplies_saved_source(path))
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let loader_sources = publication.loader_inputs.selected(&ordinary_paths)?;
        publication
            .studio_snapshot
            .with_current_saved_source_inputs(self.session.store.as_ref(), &loader_sources, || {
                serde_json::json!({
                    "status": "complete",
                    "configured": publication.options.configured,
                    "generation": publication.seq.to_string(),
                    "registry_key": publication.packs.key.to_string(),
                })
            })
    }

    /// Snapshot the current extension advertisement for the reload notification.
    pub(super) async fn pack_file_extension_report(&self) -> Vec<serde_json::Value> {
        pack_file_extension_rows(self.spec_packs().await.as_ref())
    }
}
