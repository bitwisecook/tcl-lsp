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

//! Workspace `SpecTcl` pack discovery, loading and registry installation.

use std::path::PathBuf;
use std::sync::Arc;

use tcl_source_store::SourceStore;
use tcl_spectcl::discovery::{ConfiguredDiscovery, DiscoveryOptions};
use tcl_spectcl::pack::{LoadedSourceInputs, PackSet};

/// The pack set and the source and discovery inputs that produced it.
pub struct LoadedPackConfigurationInputs {
    pub loaded: PackSet,
    pub loader_inputs: LoadedSourceInputs,
    pub discovery: ConfiguredDiscovery,
}

/// Discover workspace packs and load them from the selected source store.
/// The Studio sources must already be admitted by the caller.
#[must_use]
pub fn load_pack_configuration(
    store: Arc<dyn SourceStore>,
    options: &DiscoveryOptions,
    studio_sources: &[(PathBuf, String)],
) -> LoadedPackConfigurationInputs {
    let active_paths = studio_sources
        .iter()
        .map(|(path, _)| path.clone())
        .collect::<Vec<_>>();
    let discovery = tcl_spectcl::discovery::discover_configuration_with_active_studio_in(
        store.as_ref(),
        options,
        &active_paths,
    );
    // The bundled loader supplies the embedded packs to standalone hosts
    // whose installation does not put a specs directory beside the server.
    let (loaded, loader_inputs) =
        tcl_spectcl::bundled::load_discovered_configuration_with_studio_sources_and_inputs_in(
            store,
            &discovery,
            studio_sources,
            options.workspace_trust,
        );
    LoadedPackConfigurationInputs {
        loaded,
        loader_inputs,
        discovery,
    }
}

/// Install `packs` as the overlay of every registry key the ingress can ask
/// for: each catalogue profile and the permissive sink that `tk`, the lenient
/// `tcl` and a pack-declared environment read their store from
/// ([`tcl_registry::model::store_profiles`]). An environment left out would
/// answer every compile query with an overlay miss for the life of the
/// session.
pub fn install_pack_overlays(packs: &tcl_spectcl::PackSet) {
    for profile in tcl_registry::model::store_profiles() {
        let _ = tcl_spectcl::install::registry_with_packs(profile, packs);
    }
}
