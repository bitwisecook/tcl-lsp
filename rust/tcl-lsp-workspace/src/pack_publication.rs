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

//! Currency and reporting for a settled workspace pack generation.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use tcl_dialect::DialectProfile;
use tcl_lsp_session::pack_state::PublishedPackSet;
use tcl_registry::CommandRegistry;
use tcl_source_store::SourceStore;
use tcl_spectcl::discovery::DiscoveryOptions;
use tcl_spectcl::pack::{LoadedSourceInputs, PackSet};

use crate::studio_source::{StudioSourceSnapshot, StudioSources};

/// A successfully settled pack generation and its actual discovery input.
pub struct PackConfigurationPublication {
    options: DiscoveryOptions,
    configured_sources: Vec<Vec<PathBuf>>,
    seq: u64,
    packs: Arc<PackSet>,
    studio_snapshot: StudioSourceSnapshot,
    loader_inputs: LoadedSourceInputs,
    overlays: Vec<(&'static DialectProfile, Arc<CommandRegistry>)>,
}

impl PackConfigurationPublication {
    /// Retain the actual discovery, source, generation and overlay inputs from a settled reload.
    #[must_use]
    pub fn new(
        options: DiscoveryOptions,
        configured_sources: Vec<Vec<PathBuf>>,
        seq: u64,
        packs: Arc<PackSet>,
        studio_snapshot: StudioSourceSnapshot,
        loader_inputs: LoadedSourceInputs,
        overlays: Vec<(&'static DialectProfile, Arc<CommandRegistry>)>,
    ) -> Self {
        Self {
            options,
            configured_sources,
            seq,
            packs,
            studio_snapshot,
            loader_inputs,
            overlays,
        }
    }

    /// Check the Studio lease and confirm all changes were published.
    #[must_use]
    pub fn matches_studio(&self, studio: &StudioSources) -> bool {
        studio.matches_snapshot(&self.studio_snapshot) && !studio.has_unpublished_changes()
    }

    fn overlays_current(&self) -> bool {
        !self.overlays.is_empty()
            && self.overlays.iter().all(|(profile, installed)| {
                tcl_registry::model::ingress::resolve_environment(profile.name)
                    .context_registry(
                        &tcl_registry::model::KeyedVersions::default(),
                        self.packs.key,
                    )
                    .is_ok_and(|context| Arc::ptr_eq(context.commands(), installed))
            })
    }

    /// Confirm that the published generation still represents the configured discovery.
    #[must_use]
    pub fn matches_installed(
        &self,
        options: &DiscoveryOptions,
        published: &PublishedPackSet<PackSet>,
    ) -> bool {
        options == &self.options
            && published.seq == self.seq
            && Arc::ptr_eq(&published.packs, &self.packs)
            && self.has_configured_contributions()
    }

    fn has_configured_contributions(&self) -> bool {
        self.configured_sources.len() == self.options.configured.len()
            && self.packs.load_errors.is_empty()
            && self.configured_sources.iter().all(|sources| {
                !sources.is_empty()
                    && sources.iter().all(|source| {
                        self.packs
                            .packs
                            .iter()
                            .any(|pack| pack.files.contains(source))
                    })
            })
    }

    /// Return the settled report while the host holds the publication and
    /// database currency guards. Retained source bytes must still be current.
    #[must_use]
    pub fn report_for_current_sources(&self, store: &dyn SourceStore) -> Option<serde_json::Value> {
        if !self.overlays_current() {
            return None;
        }
        let retained_paths = self.loader_inputs.retained_paths();
        let ordinary_paths = retained_paths
            .iter()
            .filter(|path| !self.studio_snapshot.supplies_saved_source(path))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let loader_sources = self.loader_inputs.selected(&ordinary_paths)?;
        self.studio_snapshot
            .with_current_saved_source_inputs(store, &loader_sources, || {
                serde_json::json!({
                    "status": "complete",
                    "configured": self.options.configured,
                    "generation": self.seq.to_string(),
                    "registry_key": self.packs.key.to_string(),
                })
            })
    }
}
