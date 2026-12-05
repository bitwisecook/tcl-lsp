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

//! Queries over the command registry and the discovered packages and installations.

use std::path::PathBuf;
use std::sync::Arc;

use tcl_ide_workspace::tcl_install as core_tcl_install;
use tcl_lsp_session::workspace_state::discover_tcl_installations;
use tcl_lsp_workspace::package_database::effective_auto_path;

use crate::Backend;
use tcl_lsp_session::document_path::DocumentPath as _;

impl Backend {
    /// `tcl-lsp.listTclInstallations` — report the Tcl installations discovered
    /// on disk (for the editor's "select a Tcl installation" picker) plus the
    /// `auto_path` currently feeding the package database. The editor writes
    /// the chosen `tcl_library` (or a custom path) back to
    /// `tclLsp.libraryPaths`.
    pub(in super::super) async fn list_tcl_installations_command(&self) -> serde_json::Value {
        let workspace = &self.session.workspace;
        let discovered = Arc::clone(&workspace.discovered_tcl);
        let editor_paths = workspace.editor_library_paths.lock().await.clone();
        let roots: Vec<PathBuf> = self
            .workspace_folder_urls()
            .await
            .iter()
            .filter_map(|f| f.document_path().map(std::borrow::Cow::into_owned))
            .collect();
        let store = Arc::clone(&self.session.store);
        crate::rt::spawn_blocking(move || {
            let installs = discovered.get_or_init(discover_tcl_installations);
            let active = effective_auto_path(
                store.as_ref(),
                &roots,
                &editor_paths,
                installs,
                core_tcl_install::tcllibpath_dirs(),
            );
            serde_json::json!({
                "installations": installs
                    .iter()
                    .map(|i| {
                        let selection = match tcl_installation_selection_paths(i) {
                            Ok((tcl_library, auto_path)) => serde_json::json!({
                                "status": "available",
                                "tclLibrary": tcl_library,
                                "autoPath": auto_path,
                            }),
                            Err(reason) => serde_json::json!({
                                "status": "unavailable",
                                "reason": reason.as_str(),
                            }),
                        };
                        serde_json::json!({
                            "version": i.version,
                            // These legacy fields are presentation only. The picker
                            // writes only the explicitly checked `selection` payload.
                            "tclLibrary": i.tcl_library.to_string_lossy(),
                            "autoPath": i.auto_path.iter()
                                .map(|p| p.to_string_lossy().into_owned())
                                .collect::<Vec<_>>(),
                            "selection": selection,
                        })
                    })
                    .collect::<Vec<_>>(),
                "activeAutoPath": active.iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect::<Vec<_>>(),
                "editorLibraryPaths": editor_paths,
            })
        })
        .await
        .unwrap_or(serde_json::Value::Null)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum TclInstallationSelectionUnavailable {
    NonUnicodeLibraryPath,
    NonUnicodeAutoPath,
}

impl TclInstallationSelectionUnavailable {
    pub(in super::super) const fn as_str(self) -> &'static str {
        match self {
            Self::NonUnicodeLibraryPath => "nonUnicodeLibraryPath",
            Self::NonUnicodeAutoPath => "nonUnicodeAutoPath",
        }
    }
}

/// Project an actual discovered installation into the exact Unicode paths the
/// editor can write back to `libraryPaths`. Lossy path strings remain display
/// fields only and can never be used as selection identity.
pub(in super::super) fn tcl_installation_selection_paths(
    installation: &core_tcl_install::TclInstallation,
) -> Result<(String, Vec<String>), TclInstallationSelectionUnavailable> {
    let tcl_library = installation
        .tcl_library
        .to_str()
        .ok_or(TclInstallationSelectionUnavailable::NonUnicodeLibraryPath)?
        .to_owned();
    let auto_path = installation
        .auto_path
        .iter()
        .map(|path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or(TclInstallationSelectionUnavailable::NonUnicodeAutoPath)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((tcl_library, auto_path))
}
