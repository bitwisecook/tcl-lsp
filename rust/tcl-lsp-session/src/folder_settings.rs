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

//! Configuration overrides retained for each workspace folder.

use std::collections::HashSet;

use tcl_diagnostics::analyser::NonAsciiMode;
use tcl_session::feature_toggles::FeatureToggles;

use crate::analyser_inputs::{AnalyserConfigValues, AnalyserPolicyValues, ResourceAnalyserInputs};
use crate::policy_layers::PolicyLayers;
use crate::setting_parsers::{
    BigipVersionSetting, parse_bigip_version, parse_declared_targets, parse_package_provides,
    settings_non_ascii_mode,
};

/// A folder's `tclLsp.diagnostics.genericVariablePatterns` override (IRULE4002).
///
/// A 3-state resolution, distinguishing "the folder said nothing" from "the
/// folder explicitly asked for the built-in defaults" from "the folder supplied
/// its own list".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FolderGenericPatterns {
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
/// [`folder_dialects`][crate::dialect_state::DialectState::folder_dialects].
/// The setting resolution combines the two sources.
#[derive(Clone, Default)]
pub struct FolderConfig {
    /// `tclLsp.dialect` scoped to this folder.  `None` when the
    /// folder's pulled config names no dialect (or names an unknown one, which
    /// is dropped by [`tcl_registry::model::is_known_environment_name`] exactly as the
    /// `initializationOptions.folderDialects` path drops it), in which case the
    /// document falls back to the session `default_dialect`.
    pub dialect: Option<String>,
    pub feature_toggles: FeatureToggles,
    pub disabled_diagnostics: Option<HashSet<String>>,
    /// The folder's own configuration layers — the global `config.ini`, the
    /// folder-scoped editor settings and the folder's `.tcl-lsp.ini` — that
    /// its documents' policies are built from. `None` for a folder parsed
    /// from a merged payload alone (a test seam), which resolves under the
    /// session's layers.
    pub policy_layers: Option<PolicyLayers>,
    pub non_ascii_mode: Option<NonAsciiMode>,
    pub line_length: Option<u32>,
    /// `tclLsp.formatting` section override for the formatter; `None` inherits
    /// the global formatting settings.
    pub formatting: Option<serde_json::Value>,
    /// `tclLsp.style.lineLength` override (W111 threshold); `None` inherits the
    /// global value.
    pub style_line_length: Option<u32>,
    /// `tclLsp.extraCommands` override; `None` inherits the global set.
    pub extra_commands: Option<Vec<String>>,
    /// `tclLsp.packages.provides` / `[packages.provides]` override; `None`
    /// inherits the global map. The setting is `"scope": "resource"` and a
    /// `.tcl-lsp.ini` belongs to its own project, so a secondary root's
    /// declarations must not be answered with the primary root's.
    pub package_provides: Option<Vec<(String, Vec<String>)>>,
    /// `tclLsp.bigipVersion` override; `Absent` inherits the global pin. Also
    /// `"scope": "resource"` — one root may target a different BIG-IP release
    /// from its sibling.
    pub bigip_version: BigipVersionSetting,
    /// `tclLsp.targets` override; `None` inherits the global ranges. Also
    /// `"scope": "resource"`, and a `.tcl-lsp.ini` states the project's own
    /// supported range.
    pub declared_targets: Option<Vec<(String, String)>>,
    /// `tclLsp.signatureHelp.disabledCommands` override; `None` inherits the
    /// global list. `Some([])` explicitly enables every built-in signature.
    pub signature_help_disabled_commands: Option<Vec<String>>,
    /// `tclLsp.diagnostics.genericVariablePatterns` override. See
    /// [`FolderGenericPatterns`]: `Inherit` falls back to the global value,
    /// `BuiltinDefaults` selects the analyser's built-in set, and `Replace`
    /// supplies the folder's own list.
    pub generic_variable_patterns: FolderGenericPatterns,
    /// `tclLsp.libraryPaths` override; `None` inherits the global set.
    pub library_paths: Option<Vec<String>>,
    /// `tclLsp.specPacks` scoped to this folder; `None` inherits the session
    /// value. Kept per folder rather than folded into the session list
    /// because a **relative** entry here means "under this folder" — the
    /// client answered the pull for this folder's `scopeUri`. Resolving it
    /// against every root would invent packs the user never configured, and
    /// dropping it would lose a secondary folder's packs entirely in a
    /// multi-root workspace.
    pub spec_packs: Option<Vec<String>>,
    /// `.tcl-lsp.ini [project] entryPoints` — the project's "main" files (paths
    /// relative to the folder root). When set, the W120 workspace refinement
    /// treats these entries' `package require`s as available across the folder
    /// and disables the automatic `source`-graph inheritance. `None` / empty
    /// leaves auto-detection on.
    pub entry_points: Option<Vec<String>>,
    /// `tclLsp.diagnostics.exclude` override — glob patterns naming
    /// files that produce no diagnostics at all; `None` inherits the global
    /// list.  `Some` (possibly empty) whenever the folder's merged config
    /// carries the key, so a folder list replaces the global one rather
    /// than unioning with it.
    pub diagnostics_exclude: Option<Vec<String>>,
    /// `tclLsp.iruleslx` / `.tcl-lsp.ini [iruleslx.plugins]` + `[iruleslx.rules]`
    /// — the declared iRulesLX plugin associations. Held per folder
    /// because the paths are folder-relative, exactly as `entry_points` is.
    pub iruleslx: Vec<IlxPluginSpec>,
}

/// One `[iruleslx.plugins]` entry, with any `[iruleslx.rules]` directories
/// declared for the same plugin, as written in the configuration.
///
/// Paths stay unresolved here: a relative path means "under this folder", and
/// the folder root is only known where the config is read
/// by the language server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IlxPluginSpec {
    /// The `PLUGIN` word of `ILX::init`.
    pub plugin: String,
    /// The workspace directory holding `extensions/`.
    pub workspace: String,
    /// Extra directories holding callers of this plugin.
    pub extra_rule_dirs: Vec<String>,
}

/// Apply this folder's overrides to the session analyser inputs.
#[must_use]
pub fn folder_analyser_config(
    config: &FolderConfig,
    global: &AnalyserConfigValues,
) -> AnalyserConfigValues {
    let mut disabled_diagnostics = config.disabled_diagnostics.as_ref().map_or_else(
        || global.policy.disabled_diagnostics.clone(),
        |disabled| disabled.iter().cloned().collect(),
    );
    disabled_diagnostics.sort();
    AnalyserConfigValues {
        policy: AnalyserPolicyValues {
            disabled_diagnostics,
            non_ascii_mode: config
                .non_ascii_mode
                .unwrap_or(global.policy.non_ascii_mode),
            extra_commands: config
                .extra_commands
                .clone()
                .unwrap_or_else(|| global.policy.extra_commands.clone()),
            generic_variable_patterns: match &config.generic_variable_patterns {
                FolderGenericPatterns::Inherit => global.policy.generic_variable_patterns.clone(),
                FolderGenericPatterns::BuiltinDefaults => None,
                FolderGenericPatterns::Replace(list) => Some(list.clone()),
            },
        },
        resource: ResourceAnalyserInputs {
            package_provides: config
                .package_provides
                .clone()
                .unwrap_or_else(|| global.resource.package_provides.clone()),
            bigip_version: match &config.bigip_version {
                BigipVersionSetting::Present(version) => version.clone(),
                BigipVersionSetting::Absent => global.resource.bigip_version.clone(),
            },
            declared_targets: config
                .declared_targets
                .clone()
                .unwrap_or_else(|| global.resource.declared_targets.clone()),
            script_encoding: global.resource.script_encoding,
        },
    }
}

/// Parse the formatter line length, the whole `formatting` section, and the
/// `style.lineLength` (W111) threshold of a folder config.
fn parse_folder_formatting(
    obj: &serde_json::Map<String, serde_json::Value>,
    fc: &mut FolderConfig,
) {
    if let Some(len) = obj
        .get("formatting")
        .and_then(|f| f.get("lineLength"))
        .or_else(|| obj.get("formatting").and_then(|f| f.get("maxLineLength")))
        .or_else(|| obj.get("lineLength"))
        .and_then(serde_json::Value::as_u64)
    {
        fc.line_length = Some(u32::try_from(len).unwrap_or(80));
    }
    if let Some(formatting) = obj.get("formatting") {
        fc.formatting = Some(formatting.clone());
    }
    if let Some(len) = obj
        .get("style")
        .and_then(|s| s.get("lineLength"))
        .and_then(serde_json::Value::as_u64)
        .filter(|&len| len > 0)
    {
        fc.style_line_length = Some(u32::try_from(len).unwrap_or(120));
    }
}

/// Parse the `tclLsp.diagnostics` object keys of one folder's merged config
/// into `fc` — the ones that are not per-code booleans (those are the
/// policy's per-code decisions, read by [`PolicyLayers`]):
///
/// - `genericVariablePatterns` — a present array replaces the patterns
///   (`Replace`); an explicit `null` requests the analyser's built-in
///   defaults (`BuiltinDefaults`); an absent key inherits the global value
///   (`Inherit`, the default).
/// - `exclude` — glob patterns naming files that produce no
///   diagnostics at all. `Some` (possibly empty) whenever the merged config
///   carries the key, so a folder list replaces the global one rather than
///   unioning with it.
fn parse_folder_diagnostics(
    obj: &serde_json::Map<String, serde_json::Value>,
    fc: &mut FolderConfig,
) {
    let Some(diagnostics) = obj
        .get("diagnostics")
        .and_then(serde_json::Value::as_object)
    else {
        return;
    };
    if let Some(value) = diagnostics.get("genericVariablePatterns") {
        if let Some(patterns) = value.as_array() {
            fc.generic_variable_patterns = FolderGenericPatterns::Replace(
                patterns
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect(),
            );
        } else if value.is_null() {
            fc.generic_variable_patterns = FolderGenericPatterns::BuiltinDefaults;
        }
    }
    if let Some(patterns) = diagnostics
        .get("exclude")
        .and_then(serde_json::Value::as_array)
    {
        fc.diagnostics_exclude = Some(
            patterns
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        );
    }
}

fn normalise_disabled_signature_commands(values: &[serde_json::Value]) -> Vec<String> {
    let mut commands: Vec<String> = values
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|command| !command.is_empty())
        .map(tcl_syntax::naming::normalise_qualified_name)
        .collect();
    commands.sort();
    commands.dedup();
    commands
}

/// The normalised command names for which signature help is disabled.
pub fn signature_help_disabled_commands(cfg: &serde_json::Value) -> Option<Vec<String>> {
    cfg.get("signatureHelp")
        .and_then(|section| section.get("disabledCommands"))
        .and_then(serde_json::Value::as_array)
        .map(|commands| normalise_disabled_signature_commands(commands))
}

/// Parse the merged settings for one folder. Missing keys keep inherited values.
pub fn parse_folder_config(cfg: &serde_json::Value) -> Option<FolderConfig> {
    let obj = cfg.as_object()?;
    let mut fc = FolderConfig::default();
    // `tclLsp.dialect` scoped to this folder.  Validated with the
    // same predicate the `initializationOptions.folderDialects` path uses, so an
    // unknown name is dropped (the folder inherits the session default) rather
    // than pinning documents to a dialect no provider can resolve.
    if let Some(dialect) = obj
        .get("dialect")
        .and_then(serde_json::Value::as_str)
        .filter(|d| tcl_registry::model::is_known_environment_name(d))
    {
        fc.dialect = Some(dialect.to_owned());
    }
    if let Some(features) = obj.get("features").and_then(serde_json::Value::as_object) {
        fc.feature_toggles.apply(features);
    }
    // `xcDiagnostics.enabled` is a config section, not a `features.*` key
    // (see `pull_and_apply_config`) — map it onto the toggle for the folder.
    if let Some(flag) = obj
        .get("xcDiagnostics")
        .and_then(|x| x.get("enabled"))
        .and_then(serde_json::Value::as_bool)
    {
        fc.feature_toggles.set_flag("xcDiagnostics", flag);
    }
    parse_folder_formatting(obj, &mut fc);
    // `tclLsp.extraCommands` per-folder override.
    if let Some(cmds) = obj
        .get("extraCommands")
        .and_then(serde_json::Value::as_array)
    {
        fc.extra_commands = Some(
            cmds.iter()
                .filter_map(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        );
    }
    // The `"scope": "resource"` analyser inputs, each parsed through the same
    // normaliser the global path uses so the two cannot disagree.
    if let Some(map) = obj
        .get("packages")
        .and_then(|p| p.get("provides"))
        .and_then(serde_json::Value::as_object)
    {
        fc.package_provides = Some(parse_package_provides(map));
    }
    // `Present(None)` — an explicit empty string — clears the pin for this
    // folder rather than inheriting the global one, so it is a real override.
    fc.bigip_version = parse_bigip_version(cfg);
    if let Some(map) = obj.get("targets").and_then(serde_json::Value::as_object) {
        fc.declared_targets = Some(parse_declared_targets(map));
    }
    fc.signature_help_disabled_commands = signature_help_disabled_commands(cfg);
    parse_folder_diagnostics(obj, &mut fc);
    // `tclLsp.libraryPaths` per-folder override.
    if let Some(paths) = obj
        .get("libraryPaths")
        .and_then(serde_json::Value::as_array)
    {
        fc.library_paths = Some(
            paths
                .iter()
                .filter_map(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        );
    }
    // `tclLsp.specPacks` per-folder override. Trimmed and emptied-dropped
    // exactly as the session-scope parse does, so the two paths cannot
    // disagree about what an entry is.
    if let Some(paths) = obj.get("specPacks").and_then(serde_json::Value::as_array) {
        fc.spec_packs = Some(
            paths
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        );
    }
    // `.tcl-lsp.ini [project] entryPoints` per-folder value.
    if let Some(points) = obj.get("entryPoints").and_then(serde_json::Value::as_array) {
        fc.entry_points = Some(
            points
                .iter()
                .filter_map(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        );
    }
    fc.iruleslx = parse_ilx_plugins(obj);
    // The non-ASCII helper expects the value wrapped under `tclLsp`; the
    // per-folder pull hands us the section content directly.
    let wrapped = serde_json::json!({ "tclLsp": cfg });
    fc.non_ascii_mode = settings_non_ascii_mode(&wrapped);
    // The merged payload as a lone editor layer — the test seam's skip. The
    // configuration pull overwrites it with the production skip of the
    // folder's own three layers, which also become its policy.
    fc.disabled_diagnostics = Some(
        PolicyLayers {
            editor: cfg.clone(),
            ..PolicyLayers::default()
        }
        .production_skip(),
    );
    Some(fc)
}

/// `tclLsp.iruleslx.plugins` / `.rules` → the folder's declared iRulesLX plugin
/// associations.
///
/// A `rules` entry for a plugin with no `plugins` entry is dropped: extra
/// caller directories are only meaningful once the plugin's own workspace is
/// known, and keeping a half-declaration would silently widen the search for a
/// plugin that still resolves by the directory-name convention — an
/// association the user did not make.
fn parse_ilx_plugins(obj: &serde_json::Map<String, serde_json::Value>) -> Vec<IlxPluginSpec> {
    let Some(ilx) = obj.get("iruleslx").and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    let Some(plugins) = ilx.get("plugins").and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    let rules = ilx.get("rules").and_then(serde_json::Value::as_object);
    let mut out: Vec<IlxPluginSpec> = plugins
        .iter()
        .filter_map(|(plugin, workspace)| {
            let workspace = workspace.as_str()?.trim();
            (!plugin.is_empty() && !workspace.is_empty()).then(|| IlxPluginSpec {
                plugin: plugin.clone(),
                workspace: workspace.to_owned(),
                extra_rule_dirs: rules
                    .and_then(|r| r.get(plugin))
                    .and_then(serde_json::Value::as_array)
                    .map_or_default(|dirs| {
                        dirs.iter()
                            .filter_map(serde_json::Value::as_str)
                            .map(str::trim)
                            .filter(|d| !d.is_empty())
                            .map(str::to_owned)
                            .collect()
                    }),
            })
        })
        .collect();
    // A JSON object has no guaranteed order; a stable one keeps the resolved
    // candidate list (and so an ambiguity report) reproducible.
    out.sort_by(|a, b| a.plugin.cmp(&b.plugin));
    out
}
