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

//! Resource-scoped inputs shared by tracked and standalone analysis.

use std::collections::HashSet;
use std::hash::RandomState;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ls_types::Uri;
use tcl_diagnostics::analyser::{Analyser, NonAsciiMode};

use crate::Session;
use crate::fresh_analysis_cache::FreshAnalyserInputs;

/// The analyser inputs `VS Code` declares `"scope": "resource"` — settings whose
/// value belongs to the document rather than the session.
///
/// Bundled rather than passed as three more positional arguments: wired one at
/// a time, each reaches only a subset of the analyser construction sites, and a
/// resource-scoped input missing from a site is silently off for every analysis
/// that does not go through salsa. A single value that every site applies makes
/// the *next* resource-scoped input a one-line change here instead of an audit.
///
/// The host resolves folder overrides before supplying these inputs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResourceAnalyserInputs {
    /// `tclLsp.packages.provides` / `[packages.provides]` — what a package's
    /// loader additionally brings up.
    pub package_provides: Vec<(String, Vec<String>)>,
    /// `tclLsp.bigipVersion` — the keyed library-version axis; `None` is the
    /// oldest-supported default.
    pub bigip_version: Option<String>,
    /// `tclLsp.targets` — declared version-target ranges as
    /// `(provider, range)`. Empty leaves range mode off.
    pub declared_targets: Vec<(String, String)>,
    /// `tclLsp.sourceEncoding` — session-wide, carried with the rest so every
    /// analyser a document is built with reads its text the same way.
    pub script_encoding: tcl_cmd_core::encoding::ScriptEncoding,
}

impl ResourceAnalyserInputs {
    /// Read every input off a salsa [`AnalyserConfig`](tcl_db::AnalyserConfig)
    /// handle.
    ///
    /// The handle already contains the resolved settings for the document.
    #[must_use]
    pub fn from_db_config(config: tcl_db::AnalyserConfig, db: &dyn salsa::Database) -> Self {
        Self {
            package_provides: config.package_provides(db).clone(),
            bigip_version: config.bigip_version(db).clone(),
            declared_targets: config.targets(db).clone(),
            script_encoding: config.script_encoding(db),
        }
    }

    /// Hand every input to `analyser`. The one place a new resource-scoped
    /// input has to be wired for all construction sites to carry it.
    #[must_use]
    pub fn apply(self, analyser: Analyser) -> Analyser {
        analyser
            .with_package_provides(self.package_provides)
            .with_bigip_version(self.bigip_version)
            .with_declared_targets(self.declared_targets)
            .with_script_encoding(self.script_encoding)
    }
}

/// Diagnostic and language policy settings for tracked analysis.
#[derive(PartialEq, Eq)]
pub struct AnalyserPolicyValues {
    /// Sorted codes disabled at analysis time.
    pub disabled_diagnostics: Vec<String>,
    /// Non-ASCII source warning policy.
    pub non_ascii_mode: NonAsciiMode,
    /// Commands declared by editor or project settings.
    pub extra_commands: Vec<String>,
    /// Site-specific patterns for generic variable names.
    pub generic_variable_patterns: Option<Vec<String>>,
}

/// Resolved analyser configuration carried into a Salsa input.
#[derive(PartialEq, Eq)]
pub struct AnalyserConfigValues {
    /// Policy and declarative command inputs for the resolved resource.
    pub policy: AnalyserPolicyValues,
    /// Package, version and decoding inputs for the resolved resource.
    pub resource: ResourceAnalyserInputs,
}

/// Policy, registry and resource inputs for standalone analysis.
#[derive(Clone)]
pub struct StandaloneAnalyserInputs<Commands> {
    /// Diagnostics disabled at analysis time.
    pub disabled: HashSet<String>,
    /// Non-ASCII warning policy for this document.
    pub mode: NonAsciiMode,
    /// Commands supplied by the project or recovery analysis.
    pub extra_commands: Commands,
    /// The published `SpecTcl` overlay key.
    pub pack_key: u64,
    /// Resolved package, version and decoding policy.
    pub resource: ResourceAnalyserInputs,
}

impl<Commands> StandaloneAnalyserInputs<Commands> {
    fn configure(self, with_commands: impl FnOnce(Analyser, Commands) -> Analyser) -> Analyser {
        let analyser = Analyser::with_disabled_diagnostics(self.disabled)
            .with_rules(tcl_irules::rules())
            .with_non_ascii_mode(self.mode)
            .with_pack_overlay(self.pack_key);
        self.resource
            .apply(with_commands(analyser, self.extra_commands))
    }
}

impl StandaloneAnalyserInputs<HashSet<String, RandomState>> {
    /// Capture the resolved standalone settings for a tracked source.
    #[must_use]
    pub fn from_db_config(config: tcl_db::AnalyserConfig, db: &dyn salsa::Database) -> Self {
        Self {
            disabled: config.disabled_diagnostics(db).iter().cloned().collect(),
            mode: config.non_ascii_mode(db),
            extra_commands: config.extra_commands(db).iter().cloned().collect(),
            pack_key: config.spec_pack_key(db),
            resource: ResourceAnalyserInputs::from_db_config(config, db),
        }
    }

    /// Build the analyser for an owned command set.
    #[must_use]
    pub fn into_analyser(self) -> Analyser {
        self.configure(Analyser::with_extra_commands)
    }
}

impl StandaloneAnalyserInputs<Arc<HashSet<String, RandomState>>> {
    /// Build the recovery analyser while retaining its shared widened command set.
    #[must_use]
    pub fn into_recovery_analyser(self) -> Analyser {
        self.configure(Analyser::with_shared_extra_commands)
    }
}

/// Build the analyser for the database handle's resolved configuration.
#[must_use]
pub fn configured_analyser_from_db_config(
    config: tcl_db::AnalyserConfig,
    db: &dyn salsa::Database,
) -> Analyser {
    StandaloneAnalyserInputs::from_db_config(config, db).into_analyser()
}

/// The configured analyser and the exact inputs that key its cached results.
pub struct FreshAnalyserSnapshot {
    pub analyser: Analyser,
    pub analyser_inputs_epoch: u64,
    pub class_factory_generation: u64,
    pub cache_inputs: FreshAnalyserInputs,
}

impl<D, P, C> Session<D, P, C> {
    /// Capture tracked analyser policy and workspace inputs without cloning
    /// the database. The supplied epoch is the host's publication clock.
    pub async fn capture_fresh_analyser(
        &self,
        uri: &Uri,
        inputs_epoch: &AtomicU64,
    ) -> FreshAnalyserSnapshot {
        // Analyse outside Salsa with the same per-folder config the cached path
        // would have used, so the result still honours folder-scoped
        // suppression and cross-file factory oracle without retaining a
        // database snapshot. Resolve the independent config stores under one
        // stable epoch: a pack/config apply can otherwise split this snapshot
        // across two generations before the analysis even starts.
        let (
            analyser_inputs_epoch,
            class_factory_generation,
            workspace_class_factories,
            disabled,
            na_mode,
            extra,
            pack_key,
            resource,
        ) = loop {
            let analyser_inputs_epoch = inputs_epoch.load(Ordering::Acquire);
            let config = self.database.resolved_db_config(uri).await;
            let (class_factory_generation, workspace_class_factories) = self
                .workspace
                .published_class_factories_for_fresh_analysis(&self.database)
                .await;
            let (disabled, na_mode, extra, pack_key, resource) = {
                let db = self.database.db.lock().await;
                (
                    config
                        .disabled_diagnostics(&*db)
                        .iter()
                        .cloned()
                        .collect::<HashSet<String>>(),
                    config.non_ascii_mode(&*db),
                    config
                        .extra_commands(&*db)
                        .iter()
                        .cloned()
                        .collect::<HashSet<String>>(),
                    config.spec_pack_key(&*db),
                    ResourceAnalyserInputs::from_db_config(config, &*db),
                )
            };
            if inputs_epoch.load(Ordering::Acquire) == analyser_inputs_epoch {
                break (
                    analyser_inputs_epoch,
                    class_factory_generation,
                    workspace_class_factories,
                    disabled,
                    na_mode,
                    extra,
                    pack_key,
                    resource,
                );
            }
        };
        let (workspace_declared_commands, workspace_source_modules, workspace_class_defs) = {
            let db = self.database.db.lock().await;
            let db_files = self.database.db_files.lock().await;
            db_files.get(uri).map_or((None, None, None), |file| {
                (
                    file.workspace_declared_commands(&*db).clone(),
                    file.workspace_source_modules(&*db).clone(),
                    file.workspace_class_defs(&*db).clone(),
                )
            })
        };
        let cache_inputs = FreshAnalyserInputs {
            disabled: disabled.clone(),
            non_ascii_mode: na_mode,
            extra_commands: extra.clone(),
            pack_key,
            resource: resource.clone(),
            workspace_declared_commands: workspace_declared_commands.clone(),
            workspace_source_modules: workspace_source_modules.clone(),
            workspace_class_defs: workspace_class_defs.clone(),
        };
        let analyser = StandaloneAnalyserInputs {
            disabled,
            mode: na_mode,
            extra_commands: extra,
            pack_key,
            resource,
        }
        .into_analyser()
        .with_workspace_class_factories(workspace_class_factories)
        .with_workspace_declared_commands(workspace_declared_commands)
        .with_workspace_source_modules(workspace_source_modules)
        .with_workspace_class_defs(workspace_class_defs);
        FreshAnalyserSnapshot {
            analyser,
            analyser_inputs_epoch,
            class_factory_generation,
            cache_inputs,
        }
    }
}
