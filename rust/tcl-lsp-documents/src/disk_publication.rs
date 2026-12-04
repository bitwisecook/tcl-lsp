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

//! Commit admitted disk sources and their derived workspace index.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ls_types::Uri;
use tcl_compiler::analyser::AnalysisResult;
use tcl_ide_workspace::workspace_index::WorkspaceIndex;
use tcl_lsp_session::project_configuration::sync_db_project_membership_with_configurations;
use tcl_lsp_session::source_inputs::{
    PublishedSourcePaths, remove_db_sources_locked, set_admitted_db_sources_locked,
};
use tcl_lsp_session::tracked_locks::{TrackedMutexGuard, TrackedWriteGuard};
use tcl_source_store::SourceStore;

use crate::path_admission::{
    DocumentPathAdmission, DocumentPathUnavailable, project_source_admission,
};

/// The complete write set acquired by the host before classifying the batch.
pub struct DiskPublicationLocks<'a> {
    pub db: TrackedMutexGuard<'a, tcl_lsp_db::TclDatabase>,
    pub files: TrackedMutexGuard<'a, HashMap<Uri, tcl_lsp_db::SourceFile>>,
    pub tombstones: tokio::sync::MutexGuard<'a, HashMap<Uri, tcl_lsp_db::SourceFile>>,
    pub project_members: tokio::sync::MutexGuard<'a, HashSet<Uri>>,
    pub project: tokio::sync::MutexGuard<'a, Option<tcl_lsp_db::Project>>,
    pub index: TrackedWriteGuard<'a, WorkspaceIndex>,
    pub seeds: tokio::sync::MutexGuard<'a, HashMap<String, Vec<String>>>,
    pub global_config: tokio::sync::MutexGuard<'a, tcl_lsp_db::AnalyserConfig>,
    pub folder_configs: tokio::sync::MutexGuard<'a, Vec<(Uri, tcl_lsp_db::AnalyserConfig)>>,
}

/// One analysed disk row paired with the path receipt checked for its URI.
pub type AdmittedDiskReplacement<'a> = (
    &'a (Uri, String, String, AnalysisResult),
    &'a Arc<DocumentPathAdmission>,
);

/// The write selection and the receipts from its original removal candidates.
///
/// Each selected URI must be paired with its checked receipt by the caller.
#[derive(Clone, Copy)]
pub struct DiskPublicationChanges<'a> {
    /// Retire the source, its project membership and its index rows.
    pub removals: &'a [&'a Uri],
    /// Retire project membership and index rows while retaining the live source.
    pub index_only_removals: &'a [&'a Uri],
    /// Install the admitted sources and their analyses in batch order.
    pub replacements: &'a [AdmittedDiskReplacement<'a>],
    /// Receipts for every removal candidate, including those the host skipped.
    pub removal_admissions: &'a [Arc<DocumentPathAdmission>],
}

/// Apply an admitted disk publication under the already acquired guards.
///
/// The host holds the publication gates and has drained database snapshots.
/// A stale path aborts before the source maps, project or index can change.
///
/// # Errors
///
/// Returns the existing path error if the source store refuses the batch.
pub fn apply_disk_publication(
    locks: DiskPublicationLocks<'_>,
    changes: DiskPublicationChanges<'_>,
    store: &dyn SourceStore,
    published_paths: &PublishedSourcePaths<DocumentPathAdmission>,
) -> Result<(), DocumentPathUnavailable> {
    let DiskPublicationChanges {
        removals,
        index_only_removals,
        replacements,
        removal_admissions,
    } = changes;
    for (row, admission) in replacements {
        admission.check_uri(&row.0)?;
    }
    debug_assert!({
        let candidates: HashSet<_> = removal_admissions.iter().map(|entry| entry.uri()).collect();
        removals
            .iter()
            .chain(index_only_removals)
            .all(|uri| candidates.contains(uri))
    });
    let admissions = replacements
        .iter()
        .map(|(_, admission)| admission.as_ref())
        .chain(removal_admissions.iter().map(Arc::as_ref))
        .collect::<Vec<_>>();
    let DiskPublicationLocks {
        mut db,
        mut files,
        mut tombstones,
        mut project_members,
        mut project,
        global_config,
        folder_configs,
        mut index,
        mut seeds,
    } = locks;
    DocumentPathAdmission::with_current(&admissions, store, || {
        let removed_members = remove_db_sources_locked(
            &mut db,
            &mut files,
            &mut tombstones,
            removals.iter().copied(),
            published_paths,
            project_source_admission,
        );
        let added_members = set_admitted_db_sources_locked(
            &mut db,
            &mut files,
            &mut tombstones,
            replacements
                .iter()
                .map(|(row, admission)| (admission.as_ref(), row.1.as_str(), row.2.as_str())),
            published_paths,
            project_source_admission,
        );
        sync_db_project_membership_with_configurations(
            &mut db,
            &files,
            &mut project_members,
            &mut project,
            (*global_config, &folder_configs),
            (
                removals
                    .iter()
                    .copied()
                    .chain(index_only_removals.iter().copied()),
                replacements.iter().map(|(row, _)| &row.0),
                removed_members || added_members,
            ),
        );
        sync_disk_index(
            &mut index,
            &mut seeds,
            removals
                .iter()
                .copied()
                .chain(index_only_removals.iter().copied()),
            replacements.iter().map(|(row, _)| (&row.0, &row.3)),
        );
    })
}

/// Apply one closed-file transaction to the workspace index and retire
/// any source-site seeds that were built from its previous contents.
fn sync_disk_index<'a>(
    index: &mut WorkspaceIndex,
    seeds: &mut HashMap<String, Vec<String>>,
    removals: impl IntoIterator<Item = &'a Uri>,
    replacements: impl IntoIterator<Item = (&'a Uri, &'a AnalysisResult)>,
) {
    for uri in removals {
        index.remove_document(uri.as_str());
        seeds.remove(uri.as_str());
    }
    for (uri, analysis) in replacements {
        index.replace_document(uri.as_str(), analysis);
        seeds.remove(uri.as_str());
    }
}
