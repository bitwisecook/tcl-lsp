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

//! Workspace folder configuration and index access for package diagnostics.

use std::path::PathBuf;

use ls_types::Uri;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lsp_diagnostics::package_refinement::{SourceInheritance, compute_source_inheritance};
use tcl_lsp_session::document_path::DocumentPath as _;

use crate::Backend;
use crate::configuration::FolderConfig;
use crate::workspace::uri_under_folder;

impl Backend {
    /// The project entry points and folder root that govern the W120
    /// inheritance for `uri`: the longest matching workspace folder's
    /// `.tcl-lsp.ini [project] entryPoints` (empty ⇒ automatic `source`-graph
    /// mode) and that folder's filesystem root (to resolve relative entry
    /// paths).
    pub(super) async fn w120_inheritance_config(
        &self,
        uri: &Uri,
    ) -> (Vec<String>, Option<PathBuf>) {
        let configs = self.session.folder_configs.lock().await;
        let mut best: Option<&(Uri, FolderConfig)> = None;
        for entry in configs.iter() {
            if uri_under_folder(uri.as_str(), entry.0.as_str())
                && best.is_none_or(|b| entry.0.as_str().len() > b.0.as_str().len())
            {
                best = Some(entry);
            }
        }
        match best {
            Some((folder, fc)) => (
                fc.entry_points.clone().unwrap_or_default(),
                folder.document_path().map(std::borrow::Cow::into_owned),
            ),
            None => (Vec::new(), None),
        }
    }

    /// Everything the workspace `source` graph contributes to `uri` — both
    /// directions plus the abstention flag — resolved live against the current
    /// index. The pull path's counterpart of the push path's inline call, so
    /// the two surfaces answer identically.
    pub(in super::super) async fn source_inheritance_for(
        &self,
        uri: &Uri,
        analysis: &AnalysisResult,
    ) -> SourceInheritance {
        let (entry_points, folder_root) = self.w120_inheritance_config(uri).await;
        let index = self.session.workspace.workspace_index.read().await;
        compute_source_inheritance(
            &index,
            uri,
            analysis,
            &entry_points,
            folder_root.as_deref(),
            self.default_package_prefer().await,
        )
    }
}
