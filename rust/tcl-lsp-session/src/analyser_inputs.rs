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
use std::sync::Arc;

use tcl_compiler::analyser::{Analyser, NonAsciiMode};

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
    /// Read every input off a salsa [`AnalyserConfig`](tcl_lsp_db::AnalyserConfig)
    /// handle.
    ///
    /// The handle already contains the resolved settings for the document.
    #[must_use]
    pub fn from_db_config(config: tcl_lsp_db::AnalyserConfig, db: &dyn salsa::Database) -> Self {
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

/// Build an `Analyser` carrying the configured disabled-diagnostics set
/// and `W108` mode.
#[must_use]
pub fn configured_analyser(
    disabled: HashSet<String>,
    mode: NonAsciiMode,
    extra_commands: HashSet<String>,
    pack_key: u64,
    resource: ResourceAnalyserInputs,
) -> Analyser {
    resource.apply(
        Analyser::with_disabled_diagnostics(disabled)
            .with_non_ascii_mode(mode)
            .with_extra_commands(extra_commands)
            .with_pack_overlay(pack_key),
    )
}

/// Build the analyser for the database handle's resolved configuration.
#[must_use]
pub fn configured_analyser_from_db_config(
    config: tcl_lsp_db::AnalyserConfig,
    db: &dyn salsa::Database,
) -> Analyser {
    configured_analyser(
        config.disabled_diagnostics(db).iter().cloned().collect(),
        config.non_ascii_mode(db),
        config.extra_commands(db).iter().cloned().collect(),
        config.spec_pack_key(db),
        ResourceAnalyserInputs::from_db_config(config, db),
    )
}

/// Build the recovery analyser with its shared widened command set.
#[must_use]
pub fn recovery_analyser(
    disabled: HashSet<String>,
    mode: NonAsciiMode,
    extra_commands: Arc<HashSet<String>>,
    pack_key: u64,
    resource: ResourceAnalyserInputs,
) -> Analyser {
    // The resource-scoped inputs must survive an incomplete buffer. They
    // decide Tk activation, what `package_requires` contains and which
    // release the version gate reads against, and this analysis is
    // *published* — and indexed — so dropping them for the keystrokes
    // between an opening brace and its match makes those diagnostics
    // flicker and republishes a degraded index entry.
    resource.apply(
        Analyser::with_disabled_diagnostics(disabled)
            .with_non_ascii_mode(mode)
            .with_shared_extra_commands(extra_commands)
            .with_pack_overlay(pack_key),
    )
}
