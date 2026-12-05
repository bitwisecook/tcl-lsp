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

pub(super) use folder_settings::resolve_ilx_specs;
pub(super) use formatter_settings::{apply_formatting_object, formatter_config_from};
pub(super) use tcl_lsp_session::folder_settings::{FolderConfig, FolderGenericPatterns};
#[cfg(test)]
pub(super) use tcl_lsp_session::folder_settings::{IlxPluginSpec, parse_folder_config};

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
