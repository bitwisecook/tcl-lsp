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

//! Commit live source inputs and their project membership.

use std::collections::{HashMap, HashSet};

use ls_types::Uri;
use tcl_lsp_session::project_configuration::sync_db_project_membership_with_configurations;
use tcl_lsp_session::source_inputs::{PublishedSourcePaths, set_admitted_db_sources_locked};
use tcl_lsp_session::tracked_locks::TrackedMutexGuard;
use tcl_source_store::SourceStore;
use tokio::sync::MutexGuard;

use crate::path_admission::{
    DocumentPathAdmission, DocumentPathUnavailable, project_source_admission,
};

/// Source bytes, dialect and path admission for one live publication.
#[derive(Clone, Copy)]
pub struct LiveSourceContents<'a> {
    pub admission: &'a DocumentPathAdmission,
    pub text: &'a str,
    pub dialect: &'a str,
    pub project_member: bool,
}

/// The smaller write set an editor-opened buffer needs for its deferred Salsa
/// and workspace-index publication.
///
/// `rehomed_source_seeds` is intentionally absent: opening a live buffer does
/// not read or mutate that map, so retaining its guard would only widen the
/// foreground contention surface.
pub struct LiveSourceLocks<'a> {
    db: TrackedMutexGuard<'a, tcl_lsp_db::TclDatabase>,
    files: TrackedMutexGuard<'a, HashMap<Uri, tcl_lsp_db::SourceFile>>,
    tombstones: MutexGuard<'a, HashMap<Uri, tcl_lsp_db::SourceFile>>,
    project_members: MutexGuard<'a, HashSet<Uri>>,
    project: MutexGuard<'a, Option<tcl_lsp_db::Project>>,
    global_config: MutexGuard<'a, tcl_lsp_db::AnalyserConfig>,
    folder_configs: MutexGuard<'a, Vec<(Uri, tcl_lsp_db::AnalyserConfig)>>,
}

impl<'a> LiveSourceLocks<'a> {
    /// Bundle the guards after the host acquires the live write set and checks
    /// for outstanding database snapshots.
    #[must_use]
    pub fn new(
        db: TrackedMutexGuard<'a, tcl_lsp_db::TclDatabase>,
        files: TrackedMutexGuard<'a, HashMap<Uri, tcl_lsp_db::SourceFile>>,
        tombstones: MutexGuard<'a, HashMap<Uri, tcl_lsp_db::SourceFile>>,
        project_members: MutexGuard<'a, HashSet<Uri>>,
        project: MutexGuard<'a, Option<tcl_lsp_db::Project>>,
        global_config: MutexGuard<'a, tcl_lsp_db::AnalyserConfig>,
        folder_configs: MutexGuard<'a, Vec<(Uri, tcl_lsp_db::AnalyserConfig)>>,
    ) -> Self {
        Self {
            db,
            files,
            tombstones,
            project_members,
            project,
            global_config,
            folder_configs,
        }
    }
}

/// Publish one live source while keeping local Salsa handles distinct from
/// cross-document project membership for edited open orphans.
///
/// The caller holds the live publication gate. The derived-state callback
/// runs synchronously after the source and project writes, under the same
/// path lease. It must avoid I/O and re-entry into the source store.
///
/// # Errors
///
/// Returns the path error if the store refuses the retained admission.
pub fn set_live_db_source_locked(
    locks: LiveSourceLocks<'_>,
    source: LiveSourceContents<'_>,
    store: &dyn SourceStore,
    publish_derived: &mut dyn FnMut(),
    published_paths: &PublishedSourcePaths<DocumentPathAdmission>,
) -> Result<(), DocumentPathUnavailable> {
    let LiveSourceContents {
        admission,
        text,
        dialect,
        project_member,
    } = source;
    admission.check_current(store)?;
    let uri = admission.uri();
    let LiveSourceLocks {
        mut db,
        mut files,
        mut tombstones,
        mut project_members,
        mut project,
        global_config,
        folder_configs,
    } = locks;
    DocumentPathAdmission::with_current(&[admission], store, || {
        let source_membership_changed = set_admitted_db_sources_locked(
            &mut db,
            &mut files,
            &mut tombstones,
            std::iter::once((admission, text, dialect)),
            published_paths,
            project_source_admission,
        );
        let (removals, additions) = if project_member {
            (None, Some(uri))
        } else {
            (Some(uri), None)
        };
        sync_db_project_membership_with_configurations(
            &mut db,
            &files,
            &mut project_members,
            &mut project,
            (*global_config, &folder_configs),
            (removals, additions, source_membership_changed),
        );
        publish_derived();
    })
}
