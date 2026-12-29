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

//! Capture, compute and publish tracked source evidence from an admitted workspace.

use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::sync::Arc;

use ls_types::Uri;
use salsa::Setter as _;
use tcl_db::{Project, SourceFile, TclDatabase};
use tcl_model::class_factories::{ClassFactoryIndex, SubclassProvidedMethods};
use tokio::sync::Mutex;

use crate::db_state::DatabaseRevision;
use crate::document_path::DocumentPath as _;
use crate::tracked_locks::{DbSnapshot, TrackedMutex, cancellable_catch};

/// A tracked source with its next call-site evidence and refresh decision.
pub type CrossFileEvidenceUpdate = (
    Uri,
    SourceFile,
    Option<Arc<tcl_unit::unit_scope::CallSiteEvidence>>,
    bool,
);

/// Publication effects from one round of call-site evidence.
#[derive(Default)]
pub struct CrossFileEvidenceChanges {
    /// Source URIs whose external call-site evidence changed.
    pub changed: Vec<Uri>,
    /// Analysed sources that need to withdraw an answer based on lost evidence.
    pub requires_self_refresh: HashSet<Uri>,
}

/// The tracked database, source handles and admission set captured together.
pub struct CrossFileEvidenceSnapshot<MemberHasher = RandomState> {
    /// Tracked query handle to drop before checking currency on the live database.
    pub snapshot: DbSnapshot<TclDatabase>,
    /// All tracked sources, including open orphans that may carry old evidence.
    pub files: Vec<(Uri, SourceFile)>,
    /// URIs admitted to the captured project.
    pub members: HashSet<Uri, MemberHasher>,
    /// The project input for queries against the captured database.
    pub project: Project,
    /// The live revision the proposed updates must match before publication.
    pub revision: DatabaseRevision,
}

/// Capture one database and project membership snapshot.
///
/// The caller holds the rehoming and live publication gates and releases them
/// before starting the project-wide query. Returns `None` if there is no project
/// or a publisher has closed snapshot admission.
pub async fn capture_cross_file_evidence_snapshot<MemberHasher: BuildHasher + Clone>(
    db_lock: &TrackedMutex<TclDatabase>,
    files_lock: &TrackedMutex<HashMap<Uri, SourceFile, impl BuildHasher>>,
    members_lock: &Mutex<HashSet<Uri, MemberHasher>>,
    project_lock: &Mutex<Option<Project>>,
) -> Option<CrossFileEvidenceSnapshot<MemberHasher>> {
    // Capture membership, project, and every input handle behind `db` in
    // publication order. Retaining non-member handles lets the write phase
    // clear an edited orphan's old project evidence. Coverage is derived from
    // the admitted Salsa inputs later; the workspace index deliberately lags
    // an ordinary edit until its diagnostics pass, so it cannot prove coverage
    // for this snapshot.
    loop {
        let db = db_lock.lock().await;
        let Ok(db_files) = files_lock.try_lock() else {
            drop(db);
            drop(files_lock.lock().await);
            continue;
        };
        let Ok(members) = members_lock.try_lock() else {
            drop(db_files);
            drop(db);
            drop(members_lock.lock().await);
            continue;
        };
        let Ok(db_project) = project_lock.try_lock() else {
            drop(members);
            drop(db_files);
            drop(db);
            drop(project_lock.lock().await);
            continue;
        };
        let &project = db_project.as_ref()?;
        let files = db_files
            .iter()
            .map(|(uri, &file)| (uri.clone(), file))
            .collect();
        let members = members.clone();
        let revision = DatabaseRevision::capture(&db);
        let snapshot = db_lock.snapshot_from(&db, "sync_cross_file_evidence")?;
        return Some(CrossFileEvidenceSnapshot {
            snapshot,
            files,
            members,
            project,
            revision,
        });
    }
}

/// Compute the proposed changes from the admitted inputs without writing to the database.
///
/// Cancellation discards the entire pending list. Consuming the snapshot releases
/// its tracked database handle before the caller can apply the result.
#[must_use]
pub fn compute_pending_cross_file_evidence(
    captured: CrossFileEvidenceSnapshot<impl BuildHasher>,
) -> Option<Vec<CrossFileEvidenceUpdate>> {
    let CrossFileEvidenceSnapshot {
        snapshot,
        files,
        members,
        project,
        ..
    } = captured;
    cancellable_catch(&snapshot, || {
        let covered = files_with_covered_load_targets(&snapshot, &files, &members, project);
        files
            .into_iter()
            .filter_map(|(uri, file)| {
                let want = if members.contains(&uri) {
                    wanted_call_site_evidence(&snapshot, &uri, file, project, &covered)
                } else {
                    None
                };
                let have = file.external_call_sites(&*snapshot).as_ref();
                let requires_self_refresh =
                    members.contains(&uri) && !covered.contains(&uri) && have.is_some();
                (!call_site_evidence_matches(have, want.as_ref())).then_some((
                    uri,
                    file,
                    want,
                    requires_self_refresh,
                ))
            })
            .collect::<Vec<_>>()
    })
    .ok()
}

/// The evidence `uri` should be carrying, or `None` when the host cannot claim
/// a closed world over its callers.
///
/// A file whose `source` target the host never indexed has a caller the project
/// cannot enumerate, so it gets **no** evidence: `None` keeps its
/// `LOADS_EXTERNAL_UNIT` boundary closed rather than letting `Some(empty)`
/// assert a closed world the scan cannot back.
fn wanted_call_site_evidence(
    db: &TclDatabase,
    uri: &Uri,
    file: SourceFile,
    project: Project,
    covered: &HashSet<Uri>,
) -> Option<Arc<tcl_unit::unit_scope::CallSiteEvidence>> {
    covered
        .contains(uri)
        .then(|| tcl_db::file_external_call_sites_for_inputs(db, file, project))
        .flatten()
}

/// The project files whose unit-loading boundaries the host can actually
/// account for — the precondition for claiming a closed world over their
/// callers.
///
/// Enumerating the configured project proves only that the server knows its own
/// files; it does not prove what a `source` boundary implies, namely that the
/// loaded unit is among them. A `source ../shared.tcl` pointing outside the
/// workspace runs a script that can call this file's procedures with anything,
/// so handing that file `Some(empty)` would re-open exactly the unsound fold
/// this guards against.
///
/// A file is covered when **every** `source` site it contains is a literal
/// path resolving to a document the project holds. A non-literal path
/// (`source [file join $dir x.tcl]`) is never covered — the target is a
/// runtime value.
///
/// `package require` / `load` are deliberately not consulted: the required
/// unit is third-party code written without knowledge of this file, so it
/// cannot name its procedures. The one way it *can* re-enter — a callback
/// this file registers — is already recorded as an opaque caller by
/// `tcl_unit::unit_scope::record_indirect_callers`.
fn files_with_covered_load_targets(
    db: &TclDatabase,
    files: &[(Uri, SourceFile)],
    members: &HashSet<Uri, impl BuildHasher>,
    project: Project,
) -> HashSet<Uri> {
    let known_paths: HashSet<std::path::PathBuf> = files
        .iter()
        .filter(|(uri, _)| members.contains(uri))
        .filter_map(|(uri, _)| uri.document_path().map(|p| p.to_path_buf()))
        .collect();
    files
        .iter()
        .filter(|(uri, _)| members.contains(uri))
        .filter(|(uri, file)| {
            let Some(targets) = tcl_db::file_source_targets_for_inputs(db, *file, project) else {
                return false;
            };
            let Some(parent) = uri.document_path().map(|p| p.to_path_buf()) else {
                return targets.is_empty();
            };
            targets.iter().all(|site| {
                site.is_literal
                    && known_paths.contains(&tcl_binding::project_paths::resolve_source_target(
                        &parent,
                        &site.raw_path,
                    ))
            })
        })
        .map(|(uri, _)| uri.clone())
        .collect()
}

/// Apply the proposed call-site evidence only while its snapshot remains current.
pub async fn apply_cross_file_evidence_if_current(
    db: &TrackedMutex<TclDatabase>,
    revision: DatabaseRevision,
    pending: Vec<CrossFileEvidenceUpdate>,
) -> CrossFileEvidenceChanges {
    let mut db = db.lock().await;
    if !revision.is_current(&db) {
        return CrossFileEvidenceChanges::default();
    }
    let mut changes = CrossFileEvidenceChanges {
        changed: Vec::with_capacity(pending.len()),
        requires_self_refresh: HashSet::new(),
    };
    for (uri, file, want, requires_self_refresh) in pending {
        if call_site_evidence_matches(file.external_call_sites(&*db).as_ref(), want.as_ref()) {
            continue;
        }
        file.set_external_call_sites(&mut *db).to(want);
        if requires_self_refresh {
            changes.requires_self_refresh.insert(uri.clone());
        }
        changes.changed.push(uri);
    }
    changes
}

/// Whether a file's stored cross-file evidence already equals what the project
/// says it should be — the compare half of the compare-then-set.
///
/// The pointer check is the steady-state fast path: `file_external_call_sites`
/// hands back the *same* memoised `Arc` the previous sync stored whenever the
/// query did not re-execute, so an unchanged project settles in one comparison
/// per file instead of a deep set comparison per file.
#[must_use]
pub fn call_site_evidence_matches(
    have: Option<&Arc<tcl_unit::unit_scope::CallSiteEvidence>>,
    want: Option<&Arc<tcl_unit::unit_scope::CallSiteEvidence>>,
) -> bool {
    match (have, want) {
        (Some(have), Some(want)) => Arc::ptr_eq(have, want) || **have == **want,
        (None, None) => true,
        _ => false,
    }
}

/// Publish declarations from other source files under the caller's DB guard.
#[must_use]
pub fn replace_workspace_declared_commands(
    db: &mut TclDatabase,
    db_files: &HashMap<Uri, SourceFile, impl BuildHasher>,
) -> Vec<Uri> {
    // A name two documents define resolves the same way on every sync.
    let mut providers = db_files
        .iter()
        .map(|(uri, &file)| (uri, file))
        .collect::<Vec<_>>();
    providers.sort_by(|(left, _), (right, _)| left.as_str().cmp(right.as_str()));
    // Every view is read before any is published: a document's declarations
    // depend on the view it was given, so publishing as we go would make the
    // result depend on the visiting order and re-walk each provider read after
    // its own view moved.
    let wanted = providers
        .iter()
        .map(|&(uri, file)| {
            let want = tcl_db::merged_workspace_procedure_declarations(
                db,
                providers
                    .iter()
                    .filter(|(owner, _)| *owner != uri)
                    .map(|&(_, provider)| provider),
            );
            (uri, file, want)
        })
        .collect::<Vec<_>>();
    let mut changed = Vec::new();
    for (uri, file, want) in wanted {
        let have = file.workspace_declared_commands(db);
        let matches = match (have.as_ref(), want.as_ref()) {
            (Some(have), Some(want)) => Arc::ptr_eq(have, want) || **have == **want,
            (None, None) => true,
            _ => false,
        };
        if matches {
            continue;
        }
        file.set_workspace_declared_commands(db).to(want);
        changed.push(uri.clone());
    }
    changed
}

/// Publish source module loaders from the captured workspace class owners.
#[must_use]
pub fn replace_workspace_source_modules(
    db: &mut TclDatabase,
    db_files: &HashMap<Uri, SourceFile, impl BuildHasher>,
    classes_by_uri: &HashMap<String, Vec<String>, impl BuildHasher>,
) -> Vec<Uri> {
    let providers: Vec<(Uri, tcl_model::input::TrustedSourceModuleLoader)> = db_files
        .iter()
        .filter_map(|(uri, &file)| {
            let mut names = classes_by_uri.get(uri.as_str())?.clone();
            names.sort_unstable();
            names.dedup();
            let path = file
                .path(db)
                .clone()
                .unwrap_or_else(|| uri.as_str().to_owned());
            Some((
                uri.clone(),
                tcl_model::input::TrustedSourceModuleLoader::workspace_document(
                    path,
                    file.text(db),
                    names,
                ),
            ))
        })
        .collect();
    let mut changed = Vec::new();
    for (uri, &file) in db_files {
        let modules = providers
            .iter()
            .filter(|(owner, _)| owner != uri)
            .map(|(_, loader)| loader.clone())
            .collect::<Vec<_>>();
        let want = (!modules.is_empty()).then(|| Arc::new(modules));
        if file.workspace_source_modules(db) == &want {
            continue;
        }
        file.set_workspace_source_modules(db).to(want);
        changed.push(uri.clone());
    }
    changed
}

/// Publish the foreign class records each document can meet.
#[must_use]
pub fn replace_workspace_class_defs(
    db: &mut TclDatabase,
    db_files: &HashMap<Uri, SourceFile, impl BuildHasher>,
    wanted: &HashMap<Uri, Arc<tcl_binding::declarations::WorkspaceClassDefs>, impl BuildHasher>,
) -> Vec<Uri> {
    let mut changed = Vec::new();
    for (uri, &file) in db_files {
        let want = wanted.get(uri);
        if file.workspace_class_defs(db).as_ref() == want {
            continue;
        }
        file.set_workspace_class_defs(db).to(want.cloned());
        changed.push(uri.clone());
    }
    changed
}

/// Publish each source's share of the captured subclass-method index.
#[must_use]
pub fn replace_workspace_subclass_methods(
    db: &mut TclDatabase,
    db_files: &HashMap<Uri, SourceFile, impl BuildHasher>,
    classes_by_uri: &HashMap<String, Vec<String>, impl BuildHasher>,
    full: &SubclassProvidedMethods,
) -> Vec<Uri> {
    let mut changed = Vec::new();
    for (uri, &file) in db_files {
        let slice: tcl_model::class_factories::SubclassProvidedMethods = classes_by_uri
            .get(uri.as_str())
            .into_iter()
            .flatten()
            .filter_map(|qname| {
                full.get(qname)
                    .map(|methods| (qname.clone(), methods.clone()))
            })
            .collect();
        let want = (!slice.is_empty()).then(|| Arc::new(slice));
        let have = file.workspace_subclass_methods(db);
        let matches = match (have.as_ref(), want.as_ref()) {
            (Some(have), Some(want)) => Arc::ptr_eq(have, want) || **have == **want,
            (None, None) => true,
            _ => false,
        };
        if matches {
            continue;
        }
        file.set_workspace_subclass_methods(db).to(want);
        changed.push(uri.clone());
    }
    changed
}

/// Apply a current workspace class-factory index to its changed consumers.
#[must_use]
pub fn replace_workspace_class_factories(
    db: &mut TclDatabase,
    pending: Vec<(Uri, SourceFile)>,
    want: Option<&Arc<ClassFactoryIndex>>,
) -> Vec<Uri> {
    let mut changed = Vec::with_capacity(pending.len());
    for (uri, file) in pending {
        if file.workspace_class_factories(db).as_deref() == want.map(Arc::as_ref) {
            continue;
        }
        file.set_workspace_class_factories(db).to(want.cloned());
        changed.push(uri);
    }
    changed
}

/// Whether the cross-file refresh gave `uri` something that can actually
/// change its own result.
///
/// Two independent facts qualify, and both distinguish "the project has
/// something to say about this file" from "the project was enumerated and had
/// nothing to add" — the latter cannot change the file's analysis, so it must
/// not trigger a second, identical publish:
///
/// * its **call-site evidence** names a caller — what retracts an
///   interprocedural fold;
/// * the workspace's **class-factory index** is non-empty — a
///   `Meta create Name …` in this file is recorded or abstained on depending
///   on it, so a file that publishes before the index arrives publishes
///   without the classes it manufactures.
///
/// Lock order is `db` → `db_files`.
pub async fn refresh_can_change_result(
    db: &TrackedMutex<TclDatabase>,
    db_files: &TrackedMutex<HashMap<Uri, SourceFile, impl BuildHasher>>,
    uri: &Uri,
) -> bool {
    let db = db.lock().await;
    let files = db_files.lock().await;
    files.get(uri).is_some_and(|f| {
        f.external_call_sites(&*db)
            .as_ref()
            .is_some_and(|e| !e.is_empty())
            || f.workspace_class_factories(&*db).is_some()
    })
}
