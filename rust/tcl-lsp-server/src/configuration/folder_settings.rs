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

//! Apply parsed folder settings and resolve host-specific iRulesLX paths.

use std::path::Path;

use tcl_ide_f5::ilx_navigation as core_ilx;
use tcl_lsp_session::analyser_inputs::{
    AnalyserConfigValues, AnalyserPolicyValues, ResourceAnalyserInputs,
};
use tcl_lsp_session::folder_settings::{FolderConfig, IlxPluginSpec, folder_analyser_config};
use tower_lsp_server::ls_types::Uri;

use crate::Backend;

impl Backend {
    /// Store the per-folder editor configs and refresh the per-folder salsa
    /// `AnalyserConfig` handles.  A handle is created only for a folder one of
    /// whose *resolved* analyser inputs — the sorted skip, the non-ASCII mode,
    /// the extra commands, the generic variable patterns, the package
    /// provides, the BIG-IP version or the targets — differs from the
    /// session's; every other folder shares [`crate::DbState::db_config`] and its
    /// memo, so a document under it is analysed once per revision for
    /// diagnostics and symbols alike.  Existing handles are reused across
    /// re-pulls so the salsa store does not accumulate dead config inputs.
    ///
    /// A folder that stops overriding anything — or leaves the workspace — has
    /// its handle *retired* into [`crate::DbState::folder_db_config_tombstones`] with
    /// its payload cleared, not dropped, and a folder that starts overriding
    /// again revives the retired handle.  Salsa never frees an input, so
    /// dropping one leaks it: `.tcl-lsp.ini` re-pulls the whole layered config
    /// on every save, which would otherwise allocate a fresh config input per
    /// save for a folder toggling an override.
    pub(in super::super) async fn apply_folder_configs(&self, parsed: Vec<(Uri, FolderConfig)>) {
        let session = &self.session;
        let analyser_inputs_guard = session.database.analyser_inputs_gate.write().await;
        {
            let global_disabled = self.sorted_global_disabled_diagnostics().await;
            let global_mode = *self.non_ascii_mode.lock().await;
            // Per-folder `extraCommands` / `genericVariablePatterns` override the
            // process-global value when set; otherwise the folder inherits it.
            let global_extra = self.extra_commands.lock().await.clone();
            let global_generic = self.generic_variable_patterns.lock().await.clone();
            let global_provides = self.package_provides.lock().await.clone();
            let global_bigip = self.bigip_version.lock().await.clone();
            let global_targets = self.declared_targets.lock().await.clone();
            let encoding = self.declared_script_encoding();
            // Packs are a workspace fact, never a per-folder one, so every
            // folder handle carries the same key the global config does.
            let pack_key = self.spec_packs().await.key;
            let global = AnalyserConfigValues {
                policy: AnalyserPolicyValues {
                    disabled_diagnostics: global_disabled,
                    non_ascii_mode: global_mode,
                    extra_commands: global_extra,
                    generic_variable_patterns: global_generic,
                },
                resource: ResourceAnalyserInputs {
                    package_provides: global_provides,
                    bigip_version: global_bigip,
                    declared_targets: global_targets,
                    script_encoding: encoding,
                },
            };
            let configurations = parsed
                .iter()
                .filter_map(|(folder, config)| {
                    let resolved = folder_analyser_config(config, &global);
                    (resolved != global).then(|| (folder.clone(), resolved))
                })
                .collect();
            session
                .database
                .replace_folder_configurations(configurations, pack_key)
                .await;
        }
        *self.session.folder_configs.lock().await = parsed;
        // The folder chain is what every per-URI knob in `diag_inputs` resolves
        // through, so a replaced chain retires the scheduler's cached copies for
        // the same reason `apply_global_config` does.
        self.invalidate_diag_inputs();
        drop(analyser_inputs_guard);
    }

    async fn sorted_global_disabled_diagnostics(&self) -> Vec<String> {
        let mut global_disabled: Vec<String> = self
            .disabled_diagnostics
            .lock()
            .await
            .iter()
            .cloned()
            .collect();
        global_disabled.sort();
        global_disabled
    }
}

/// Resolve one folder's declared specs against that folder's root.
///
/// A relative path means "under this folder"; an absolute one is taken as
/// given. Both are lexically normalised, so a declaration written as
/// `../shared/ws` compares equal to the same directory reached from a
/// document's own ancestors — which is what lets the JavaScript end recognise
/// a declared workspace.
pub(in super::super) fn resolve_ilx_specs(
    specs: &[IlxPluginSpec],
    root: &Path,
) -> Vec<core_ilx::IlxPluginRoot> {
    specs
        .iter()
        .map(|spec| core_ilx::IlxPluginRoot {
            plugin: spec.plugin.clone(),
            workspace: tcl_ide_workspace::source_graph::resolve_under(root, &spec.workspace),
            extra_rule_dirs: spec
                .extra_rule_dirs
                .iter()
                .map(|dir| tcl_ide_workspace::source_graph::resolve_under(root, dir))
                .collect(),
        })
        .collect()
}
