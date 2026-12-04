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

//! Workspace `SpecTcl` pack discovery, loading, registry installation and reporting.

use std::path::PathBuf;
use std::sync::Arc;

use tcl_lsp_session::pack_state::PackState;
use tcl_registry::CommandRegistry;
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

/// Resolve the dialect against the installed workspace pack generation.
pub async fn registry_for_dialect(
    packs: &PackState<PackSet>,
    dialect: &str,
) -> Arc<CommandRegistry> {
    let packs = packs.snapshot().await;
    if packs.key != 0 {
        return tcl_spectcl::install::registry_for_dialect_with_packs(dialect, &packs);
    }
    // The tracked query uses this same empty-overlay registry cache.
    Arc::clone(
        tcl_registry::model::resolve_environment(dialect)
            .default_context_registry()
            .commands(),
    )
}

/// Summarise the loaded packs for `tcl-lsp.getEffectiveConfig` in pack order.
#[must_use]
pub fn loaded_pack_rows(packs: &PackSet) -> Vec<serde_json::Value> {
    packs
        .packs
        .iter()
        .map(|pack| {
            serde_json::json!({
                "name": pack.name,
                "tier": pack.tier.label(),
                "commands": pack.commands.len(),
                "files": pack
                    .files
                    .iter()
                    .map(|f| f.display().to_string())
                    .collect::<Vec<String>>(),
            })
        })
        .collect()
}

/// Advertise the discovered packs' extensions to editors that can register
/// associations at runtime. The first claim for an extension supplies its
/// row, and the rows are sorted by extension.
///
/// The shipped catalogue's extensions are already registered by editors.
/// Other extensions use the claiming dialect's editor language ID when it
/// has one, with plain `tcl` as the fallback.
#[must_use]
pub fn pack_file_extension_rows(packs: &PackSet) -> Vec<serde_json::Value> {
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<serde_json::Value> = Vec::new();
    for pack in &packs.packs {
        for row in &pack.file_extensions {
            if seen.contains(&row.extension) {
                continue;
            }
            // Static editor associations follow the catalogue profiles.
            // Environment detection also covers extensions such as `.test`
            // that a pack can still advertise.
            if tcl_dialect::DialectProfile::all().iter().any(|p| {
                p.file_extensions
                    .iter()
                    .any(|e| e.extension == row.extension)
            }) {
                continue;
            }
            seen.push(row.extension.clone());
            let language_id = row
                .dialect
                .and_then(tcl_registry::model::resolve_known_environment)
                .and_then(|environment| environment.definition.editor_identity)
                .map_or("tcl", tcl_dialect::model::EditorLanguageIdentityId::as_str);
            out.push(serde_json::json!({
                "extension": row.extension,
                "association_glob": tcl_registry::dialects::extension_globs_any_case([row.extension.as_str()])
                        .ok()
                        .and_then(|patterns| patterns.into_iter().next())
                        .map(|pattern| pattern.strip_prefix("**/").unwrap_or(&pattern).to_owned()),
                "dialect": row.dialect,
                "language_id": language_id,
                "display_name": row.display_name,
                "pack": pack.name,
            }));
        }
        // Advertise environment claims so editors can attach to those files.
        for environment in &pack.environments {
            let resolved = tcl_registry::model::resolve_known_environment(&environment.id);
            let language_id = resolved
                .as_ref()
                .and_then(|environment| environment.definition.editor_identity)
                .map_or("tcl", tcl_dialect::model::EditorLanguageIdentityId::as_str);
            for claim in &environment.file_extensions {
                let extension = claim.extension.as_ref();
                if seen.iter().any(|prior| prior == extension)
                    || tcl_dialect::DialectProfile::all()
                        .iter()
                        .any(|p| p.file_extensions.iter().any(|e| e.extension == extension))
                {
                    continue;
                }
                seen.push(extension.to_owned());
                out.push(serde_json::json!({
                    "extension": extension,
                    "dialect": environment.id,
                    "language_id": language_id,
                    "display_name": claim.display_name.as_ref(),
                    "pack": pack.name,
                }));
            }
        }
    }
    out.sort_by(|a, b| a["extension"].as_str().cmp(&b["extension"].as_str()));
    out
}
