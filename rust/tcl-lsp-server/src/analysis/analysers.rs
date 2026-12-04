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

//! Synchronising editor analyser configuration with the database.

use super::super::Backend;
use std::sync::Arc;
use tcl_lsp_session::analyser_inputs::{
    AnalyserConfigValues, AnalyserPolicyValues, ResourceAnalyserInputs,
};

impl Backend {
    /// Mirror the editor analyser config (disabled diagnostics + non-ASCII
    /// mode) onto the salsa `AnalyserConfig` input.  The disabled set is
    /// sorted so the input value is stable (a `HashSet` iteration order change
    /// must not look like an edit to salsa).
    ///
    /// The pack key also reaches every folder's own handle: packs are a
    /// workspace fact, never a per-folder one (see
    /// [`Self::apply_folder_configs`]), and a pack reload lands after the
    /// configuration pull that created those handles.
    pub(in super::super) async fn sync_db_config(&self, pack_key: u64) {
        let mut disabled: Vec<String> = self
            .disabled_diagnostics
            .lock()
            .await
            .iter()
            .cloned()
            .collect();
        disabled.sort();
        let mode = *self.non_ascii_mode.lock().await;
        let extra_commands = self.extra_commands.lock().await.clone();
        let generic_variable_patterns = self.generic_variable_patterns.lock().await.clone();
        let bigip_version = self.bigip_version.lock().await.clone();
        let declared_targets = self.declared_targets.lock().await.clone();
        let package_provides = self.package_provides.lock().await.clone();
        let values = AnalyserConfigValues {
            policy: AnalyserPolicyValues {
                disabled_diagnostics: disabled,
                non_ascii_mode: mode,
                extra_commands,
                generic_variable_patterns,
            },
            resource: ResourceAnalyserInputs {
                package_provides,
                bigip_version,
                declared_targets,
                script_encoding: self.declared_script_encoding(),
            },
        };
        self.session
            .database
            .sync_global_configuration(values, pack_key)
            .await;
    }
}
