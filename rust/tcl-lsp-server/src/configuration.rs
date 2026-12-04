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

//! Editor and project settings: the pull, the layers, per-folder overrides and the values a document resolves.

use std::collections::HashSet;

use tcl_compiler::analyser::NonAsciiMode;
use tcl_lsp_diagnostics::policy_layers::PolicyLayers;
use tcl_lsp_session::setting_parsers::BigipVersionSetting;
use tcl_session::feature_toggles::FeatureToggles;
use tower_lsp_server::ls_types::Uri;

use crate::workspace::uri_under_folder;

mod feature_toggles;
mod folder_settings;
mod formatter_settings;
mod global_settings;
mod reload;
mod requests;
mod resolved_settings;

pub(super) use tcl_lsp_session::analyser_inputs::ResourceAnalyserInputs;

#[cfg(test)]
pub(super) use folder_settings::parse_folder_config;
pub(super) use folder_settings::resolve_ilx_specs;
pub(super) use formatter_settings::{apply_formatting_object, formatter_config_from};

/// A folder's `tclLsp.diagnostics.genericVariablePatterns` override (IRULE4002).
///
/// A 3-state resolution, distinguishing "the folder said nothing" from "the
/// folder explicitly asked for the built-in defaults" from "the folder supplied
/// its own list".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum FolderGenericPatterns {
    /// The folder did not set the value: inherit the process-global
    /// `genericVariablePatterns`.
    #[default]
    Inherit,
    /// The folder set the value to the built-in default patterns: the analyser
    /// uses its built-in generic-name set.
    BuiltinDefaults,
    /// The folder supplied its own list: replace the built-in patterns with it.
    Replace(Vec<String>),
}

/// One workspace folder's editor configuration overrides.
///
/// Each field is `None` (or empty) when the folder's pulled `tclLsp` config
/// did not set it, in which case the resolver falls back to the process-global
/// value.  In a multi-root workspace each root can
/// carry its own diagnostics, optimiser, formatting, dialect, and feature
/// settings.  The other source of a per-folder dialect —
/// `initializationOptions.folderDialects` — lives in
/// [`folder_dialects`][tcl_lsp_session::dialect_state::DialectState::folder_dialects].
/// [`Backend::folder_dialect_overrides`] merges the two.
#[derive(Clone, Default)]
pub(super) struct FolderConfig {
    /// `tclLsp.dialect` scoped to this folder.  `None` when the
    /// folder's pulled config names no dialect (or names an unknown one, which
    /// is dropped by [`is_known_dialect_name`] exactly as the
    /// `initializationOptions.folderDialects` path drops it), in which case the
    /// document falls back to the session `default_dialect`.
    pub(super) dialect: Option<String>,
    pub(super) feature_toggles: FeatureToggles,
    pub(super) disabled_diagnostics: Option<HashSet<String>>,
    /// The folder's own configuration layers — the global `config.ini`, the
    /// folder-scoped editor settings and the folder's `.tcl-lsp.ini` — that
    /// its documents' policies are built from. `None` for a folder parsed
    /// from a merged payload alone (a test seam), which resolves under the
    /// session's layers.
    pub(super) policy_layers: Option<PolicyLayers>,
    pub(super) non_ascii_mode: Option<NonAsciiMode>,
    pub(super) line_length: Option<u32>,
    /// `tclLsp.formatting` section override for the formatter; `None` inherits
    /// the global formatting settings.
    pub(super) formatting: Option<serde_json::Value>,
    /// `tclLsp.style.lineLength` override (W111 threshold); `None` inherits the
    /// global value.
    pub(super) style_line_length: Option<u32>,
    /// `tclLsp.extraCommands` override; `None` inherits the global set.
    pub(super) extra_commands: Option<Vec<String>>,
    /// `tclLsp.packages.provides` / `[packages.provides]` override; `None`
    /// inherits the global map. The setting is `"scope": "resource"` and a
    /// `.tcl-lsp.ini` belongs to its own project, so a secondary root's
    /// declarations must not be answered with the primary root's.
    pub(super) package_provides: Option<Vec<(String, Vec<String>)>>,
    /// `tclLsp.bigipVersion` override; `Absent` inherits the global pin. Also
    /// `"scope": "resource"` — one root may target a different BIG-IP release
    /// from its sibling.
    pub(super) bigip_version: BigipVersionSetting,
    /// `tclLsp.targets` override; `None` inherits the global ranges. Also
    /// `"scope": "resource"`, and a `.tcl-lsp.ini` states the project's own
    /// supported range.
    pub(super) declared_targets: Option<Vec<(String, String)>>,
    /// `tclLsp.signatureHelp.disabledCommands` override; `None` inherits the
    /// global list. `Some([])` explicitly enables every built-in signature.
    pub(super) signature_help_disabled_commands: Option<Vec<String>>,
    /// `tclLsp.diagnostics.genericVariablePatterns` override. See
    /// [`FolderGenericPatterns`]: `Inherit` falls back to the global value,
    /// `BuiltinDefaults` selects the analyser's built-in set, and `Replace`
    /// supplies the folder's own list.
    pub(super) generic_variable_patterns: FolderGenericPatterns,
    /// `tclLsp.libraryPaths` override; `None` inherits the global set.
    pub(super) library_paths: Option<Vec<String>>,
    /// `tclLsp.specPacks` scoped to this folder; `None` inherits the session
    /// value. Kept per folder rather than folded into the session list
    /// because a **relative** entry here means "under this folder" — the
    /// client answered the pull for this folder's `scopeUri`. Resolving it
    /// against every root would invent packs the user never configured, and
    /// dropping it would lose a secondary folder's packs entirely in a
    /// multi-root workspace.
    pub(super) spec_packs: Option<Vec<String>>,
    /// `.tcl-lsp.ini [project] entryPoints` — the project's "main" files (paths
    /// relative to the folder root). When set, the W120 workspace refinement
    /// treats these entries' `package require`s as available across the folder
    /// and disables the automatic `source`-graph inheritance. `None` / empty
    /// leaves auto-detection on.
    pub(super) entry_points: Option<Vec<String>>,
    /// `tclLsp.diagnostics.exclude` override — glob patterns naming
    /// files that produce no diagnostics at all; `None` inherits the global
    /// list.  `Some` (possibly empty) whenever the folder's merged config
    /// carries the key, so a folder list replaces the global one rather
    /// than unioning with it.
    pub(super) diagnostics_exclude: Option<Vec<String>>,
    /// `tclLsp.iruleslx` / `.tcl-lsp.ini [iruleslx.plugins]` + `[iruleslx.rules]`
    /// — the declared iRulesLX plugin associations. Held per folder
    /// because the paths are folder-relative, exactly as `entry_points` is.
    pub(super) iruleslx: Vec<IlxPluginSpec>,
}

/// One `[iruleslx.plugins]` entry, with any `[iruleslx.rules]` directories
/// declared for the same plugin, as written in the configuration.
///
/// Paths stay unresolved here: a relative path means "under this folder", and
/// the folder root is only known where the config is read
/// ([`Backend::ilx_plugin_roots`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IlxPluginSpec {
    /// The `PLUGIN` word of `ILX::init`.
    pub(super) plugin: String,
    /// The workspace directory holding `extensions/`.
    pub(super) workspace: String,
    /// Extra directories holding callers of this plugin.
    pub(super) extra_rule_dirs: Vec<String>,
}

/// The deepest workspace folder containing `uri` — the folder itself when a
/// folder URI was passed. That is the scope whose overrides every per-folder
/// value resolved through, so `tcl-lsp.getEffectiveConfig` reports it beside
/// them.
pub(super) fn deepest_folder_containing(uri: &Uri, folders: &[Uri]) -> Option<String> {
    folders
        .iter()
        .filter(|folder| uri_under_folder(uri.as_str(), folder.as_str()))
        .max_by_key(|folder| folder.as_str().len())
        .map(|folder| folder.as_str().to_owned())
}

/// Pick the value associated with the **longest** folder URI that `uri` sits
/// under.
pub(super) fn longest_folder_match<'a, T>(entries: &'a [(Uri, T)], uri: &Uri) -> Option<&'a T> {
    tcl_session::dialects::longest_folder_match(
        uri.as_str(),
        entries
            .iter()
            .map(|(folder, value)| (folder.as_str(), value)),
    )
}
