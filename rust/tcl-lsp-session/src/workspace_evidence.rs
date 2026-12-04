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

//! Compare and publish tracked source evidence from an admitted workspace.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::sync::Arc;

use ls_types::Uri;
use salsa::Setter as _;
use tcl_lsp_db::{SourceFile, TclDatabase};
use tcl_model::class_factories::{ClassFactoryIndex, SubclassProvidedMethods};

use crate::db_state::DatabaseRevision;
use crate::tracked_locks::TrackedMutex;

/// A tracked source with its next call-site evidence and refresh decision.
pub type CrossFileEvidenceUpdate = (
    Uri,
    SourceFile,
    Option<Arc<tcl_compiler::unit_scope::CallSiteEvidence>>,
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
    have: Option<&Arc<tcl_compiler::unit_scope::CallSiteEvidence>>,
    want: Option<&Arc<tcl_compiler::unit_scope::CallSiteEvidence>>,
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
    let mut changed = Vec::new();
    for (uri, &file) in db_files {
        let want = tcl_lsp_db::merged_workspace_procedure_declarations(
            db,
            providers
                .iter()
                .filter(|(owner, _)| *owner != uri)
                .map(|&(_, provider)| provider),
        );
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
