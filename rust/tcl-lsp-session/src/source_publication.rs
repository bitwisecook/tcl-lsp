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

//! Source and project writes under the host's existing publication guards.

use std::collections::{HashMap, HashSet};

use ls_types::Uri;
use tokio::sync::MutexGuard;

use crate::project_configuration::sync_db_project_membership_with_configurations;
use crate::source_inputs::{
    PublishedSourcePaths, remove_db_sources_locked, set_admitted_db_sources_locked,
};
use crate::tracked_locks::TrackedMutexGuard;

/// Database write set acquired by the host in its established lock order.
pub struct SourcePublicationLocks<'a> {
    db: TrackedMutexGuard<'a, tcl_lsp_db::TclDatabase>,
    files: TrackedMutexGuard<'a, HashMap<Uri, tcl_lsp_db::SourceFile>>,
    tombstones: MutexGuard<'a, HashMap<Uri, tcl_lsp_db::SourceFile>>,
    project_members: MutexGuard<'a, HashSet<Uri>>,
    project: MutexGuard<'a, Option<tcl_lsp_db::Project>>,
    global_config: MutexGuard<'a, tcl_lsp_db::AnalyserConfig>,
    folder_configs: MutexGuard<'a, Vec<(Uri, tcl_lsp_db::AnalyserConfig)>>,
}

impl<'a> SourcePublicationLocks<'a> {
    /// Bundle guards already acquired by the host; this does not acquire locks.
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

    /// Retire and replace admitted disk inputs and update project membership.
    /// The caller keeps its path lease and derived index write over this call.
    pub fn publish_disk<'b, A: Clone + 'b>(
        &mut self,
        removals: impl IntoIterator<Item = &'b Uri> + Clone,
        index_only_removals: impl IntoIterator<Item = &'b Uri>,
        replacements: impl IntoIterator<Item = (&'b A, &'b str, &'b str, &'b Uri)> + Clone,
        published_paths: &PublishedSourcePaths<A>,
        project_admission: fn(&A) -> (&Uri, Option<&str>),
    ) {
        let removed = remove_db_sources_locked(
            &mut self.db,
            &mut self.files,
            &mut self.tombstones,
            removals.clone(),
            published_paths,
            project_admission,
        );
        let added = set_admitted_db_sources_locked(
            &mut self.db,
            &mut self.files,
            &mut self.tombstones,
            replacements
                .clone()
                .into_iter()
                .map(|(admission, text, dialect, _)| (admission, text, dialect)),
            published_paths,
            project_admission,
        );
        let config = (*self.global_config, self.folder_configs.as_slice());
        sync_db_project_membership_with_configurations(
            &mut self.db,
            &self.files,
            &mut self.project_members,
            &mut self.project,
            config,
            (
                removals.into_iter().chain(index_only_removals),
                replacements.into_iter().map(|(_, _, _, uri)| uri),
                removed || added,
            ),
        );
    }

    /// Publish a live input and its project membership under the caller's lease.
    pub fn publish_live<A: Clone>(
        &mut self,
        admission: &A,
        text: &str,
        dialect: &str,
        project_member: bool,
        published_paths: &PublishedSourcePaths<A>,
        project_admission: fn(&A) -> (&Uri, Option<&str>),
    ) {
        let uri = project_admission(admission).0;
        let changed = set_admitted_db_sources_locked(
            &mut self.db,
            &mut self.files,
            &mut self.tombstones,
            std::iter::once((admission, text, dialect)),
            published_paths,
            project_admission,
        );
        let (removals, additions) = if project_member {
            (None, Some(uri))
        } else {
            (Some(uri), None)
        };
        sync_db_project_membership_with_configurations(
            &mut self.db,
            &self.files,
            &mut self.project_members,
            &mut self.project,
            (*self.global_config, &self.folder_configs),
            (removals, additions, changed),
        );
    }
}
