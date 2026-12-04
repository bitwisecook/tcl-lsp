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

//! Project membership and resolved configuration in the language server database.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use ls_types::Uri;
use salsa::Setter as _;
use tcl_lsp_db::{AnalyserConfig, TclDatabase};

use crate::analyser_inputs::{AnalyserConfigValues, AnalyserPolicyValues, ResourceAnalyserInputs};
use crate::db_state::DbState;

impl DbState {
    /// Publish editor-wide inputs and refresh the pack and encoding shared by
    /// each folder. The caller resolves settings under the input write gate.
    pub async fn sync_global_configuration(&self, values: AnalyserConfigValues, pack_key: u64) {
        let AnalyserConfigValues {
            policy,
            resource:
                ResourceAnalyserInputs {
                    package_provides,
                    bigip_version,
                    declared_targets,
                    script_encoding,
                },
        } = values;
        let folders: Vec<AnalyserConfig> = self
            .folder_db_configs
            .lock()
            .await
            .iter()
            .map(|(_, handle)| *handle)
            .collect();
        let config = *self.db_config.lock().await;
        let mut db = self.db.lock().await;
        config
            .set_disabled_diagnostics(&mut *db)
            .to(policy.disabled_diagnostics);
        config
            .set_non_ascii_mode(&mut *db)
            .to(policy.non_ascii_mode);
        config.set_spec_pack_key(&mut *db).to(pack_key);
        for handle in &folders {
            handle.set_spec_pack_key(&mut *db).to(pack_key);
        }
        config
            .set_extra_commands(&mut *db)
            .to(policy.extra_commands);
        config
            .set_generic_variable_patterns(&mut *db)
            .to(policy.generic_variable_patterns);
        config.set_bigip_version(&mut *db).to(bigip_version);
        config.set_targets(&mut *db).to(declared_targets);
        config.set_package_provides(&mut *db).to(package_provides);
        config.set_script_encoding(&mut *db).to(script_encoding);
        for handle in folders {
            handle.set_script_encoding(&mut *db).to(script_encoding);
        }
    }

    /// Replace the configured folder handles under the caller's analyser input
    /// transaction. Retired handles are reused on subsequent updates.
    pub async fn replace_folder_configurations(
        &self,
        configurations: Vec<(Uri, AnalyserConfigValues)>,
        pack_key: u64,
    ) {
        let mut db = self.db.lock().await;
        let mut handles = self.folder_db_configs.lock().await;
        let mut tombstones = self.folder_db_config_tombstones.lock().await;
        let files = self.db_files.lock().await;
        let members = self.db_project_members.lock().await;
        let mut project = self.db_project.lock().await;
        let global_config = *self.db_config.lock().await;
        let mut reclaimable: HashMap<Uri, AnalyserConfig> = handles.drain(..).collect();
        for (folder, values) in configurations {
            let existing = reclaimable
                .remove(&folder)
                .or_else(|| tombstones.remove(&folder));
            let handle = publish_folder_configuration(&mut db, existing, values, pack_key);
            handles.push((folder, handle));
        }
        for (folder, handle) in reclaimable {
            clear_retired_folder_configuration(&mut db, handle);
            tombstones.insert(folder, handle);
        }
        sync_db_project_with_configurations(
            &mut db,
            &files,
            &members,
            &mut project,
            global_config,
            &handles,
        );
    }
}

fn publish_folder_configuration(
    db: &mut TclDatabase,
    previous: Option<AnalyserConfig>,
    values: AnalyserConfigValues,
    pack_key: u64,
) -> AnalyserConfig {
    let AnalyserConfigValues {
        policy:
            AnalyserPolicyValues {
                disabled_diagnostics,
                non_ascii_mode,
                extra_commands,
                generic_variable_patterns,
            },
        resource:
            ResourceAnalyserInputs {
                package_provides,
                bigip_version,
                declared_targets,
                script_encoding,
            },
    } = values;
    let handle = if let Some(handle) = previous {
        handle.set_disabled_diagnostics(db).to(disabled_diagnostics);
        handle.set_non_ascii_mode(db).to(non_ascii_mode);
        handle.set_extra_commands(db).to(extra_commands);
        handle
            .set_generic_variable_patterns(db)
            .to(generic_variable_patterns);
        handle.set_spec_pack_key(db).to(pack_key);
        handle.set_package_provides(db).to(package_provides);
        handle.set_bigip_version(db).to(bigip_version);
        handle.set_targets(db).to(declared_targets);
        handle
    } else {
        AnalyserConfig::new(
            db,
            disabled_diagnostics,
            non_ascii_mode,
            extra_commands,
            generic_variable_patterns,
            bigip_version,
            pack_key,
            declared_targets,
            package_provides,
        )
    };
    handle.set_script_encoding(db).to(script_encoding);
    handle
}

fn clear_retired_folder_configuration(db: &mut TclDatabase, handle: AnalyserConfig) {
    handle.set_disabled_diagnostics(db).to(Vec::new());
    handle.set_extra_commands(db).to(Vec::new());
    handle.set_generic_variable_patterns(db).to(None);
    handle.set_package_provides(db).to(Vec::new());
    handle.set_targets(db).to(Vec::new());
    handle.set_bigip_version(db).to(None);
}

/// Publish each admitted member's resolved configuration alongside its
/// source handle. The caller owns the source publication or configuration
/// transaction; semantic-token readers never mutate this input.
pub fn sync_db_project_with_configurations(
    db: &mut tcl_lsp_db::TclDatabase,
    files: &HashMap<Uri, tcl_lsp_db::SourceFile, impl BuildHasher>,
    members: &HashSet<Uri, impl BuildHasher>,
    project: &mut Option<tcl_lsp_db::Project>,
    global_config: tcl_lsp_db::AnalyserConfig,
    folder_configs: &[(Uri, tcl_lsp_db::AnalyserConfig)],
) {
    let mut entries = files
        .iter()
        .filter(|(uri, _)| members.contains(*uri))
        .collect::<Vec<_>>();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    let configurations = entries
        .into_iter()
        .map(|(uri, &file)| {
            let config = tcl_session::dialects::longest_folder_match(
                uri.as_str(),
                folder_configs
                    .iter()
                    .map(|(folder, cfg)| (folder.as_str(), cfg)),
            )
            .copied()
            .unwrap_or(global_config);
            (file, config)
        })
        .collect::<Vec<_>>();
    let sources = configurations.iter().map(|&(file, _)| file).collect();
    match *project {
        Some(handle) => {
            handle.set_files(db).to(sources);
            handle.set_token_configurations(db).to(Some(configurations));
        }
        None => {
            *project = Some(tcl_lsp_db::Project::with_token_configurations(
                &*db,
                sources,
                Some(configurations),
            ));
        }
    }
}

/// Apply admitted project membership changes together with each member's
/// actual folder/global configuration. Input handles stay reusable across
/// source edits and configuration changes.
pub fn sync_db_project_membership_with_configurations<'a>(
    db: &mut tcl_lsp_db::TclDatabase,
    files: &HashMap<Uri, tcl_lsp_db::SourceFile, impl BuildHasher>,
    members: &mut HashSet<Uri, impl BuildHasher>,
    project: &mut Option<tcl_lsp_db::Project>,
    configurations: (
        tcl_lsp_db::AnalyserConfig,
        &[(Uri, tcl_lsp_db::AnalyserConfig)],
    ),
    changes: (
        impl IntoIterator<Item = &'a Uri>,
        impl IntoIterator<Item = &'a Uri>,
        bool,
    ),
) {
    let (removals, additions, source_membership_changed) = changes;
    let mut membership_changed = false;
    for uri in removals {
        membership_changed = members.remove(uri) || membership_changed;
    }
    for uri in additions {
        membership_changed = members.insert(uri.clone()) || membership_changed;
    }
    if source_membership_changed || membership_changed {
        sync_db_project_with_configurations(
            db,
            files,
            members,
            project,
            configurations.0,
            configurations.1,
        );
    }
}
