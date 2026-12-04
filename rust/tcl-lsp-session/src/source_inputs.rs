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

//! Mutations and retained class information for tracked source inputs.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::{Arc, Mutex};

use ls_types::Uri;
use salsa::Setter as _;
use tcl_lsp_db::{SourceFile, TclDatabase};
use tcl_model::class_factories::ClassFactoryIndex;

/// A live database source paired with the receipt used to publish its path.
#[derive(Clone)]
pub struct PublishedSourcePath<A> {
    /// The live handle stored in the database's URI map.
    pub file: SourceFile,
    /// The checked path receipt retained for source readers.
    pub admission: Arc<A>,
}

/// The admission map paired with the database's live-file map.
pub type PublishedSourcePaths<A> = Mutex<HashMap<Uri, PublishedSourcePath<A>>>;

/// Replace admitted sources while the database, live-file map and tombstones
/// are locked. Returns whether the live-file set grew.
///
/// The caller keeps the receipts current throughout the write. The projection
/// reads the URI and analyser path from the same receipt retained for the file.
#[must_use]
pub fn set_admitted_db_sources_locked<'a, A: Clone + 'a>(
    db: &mut TclDatabase,
    files: &mut HashMap<Uri, SourceFile, impl BuildHasher>,
    tombstones: &mut HashMap<Uri, SourceFile, impl BuildHasher>,
    entries: impl IntoIterator<Item = (&'a A, &'a str, &'a str)>,
    published_paths: &PublishedSourcePaths<A>,
    project_admission: fn(&A) -> (&Uri, Option<&str>),
) -> bool {
    let oracle = published_class_factories(db, files.values().copied());
    let mut membership_changed = false;
    for (admission, text, dialect) in entries {
        let (uri, analyser_path) = project_admission(admission);
        let current = files.get(uri).copied();
        let (previous, seed) = if current.is_some() {
            (current, None)
        } else {
            (tombstones.remove(uri), oracle.as_ref())
        };
        let file = replace_source_input(db, previous, text, dialect, analyser_path, seed);
        if current.is_none() {
            files.insert(uri.clone(), file);
            membership_changed = true;
        }
        published_paths
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(
                uri.clone(),
                PublishedSourcePath {
                    file,
                    admission: Arc::new(admission.clone()),
                },
            );
    }
    debug_assert_published_paths_in_step(db, files, published_paths, project_admission);
    membership_changed
}

// Readers holding only `db_files` can pair a live handle with its admission
// because writers keep both maps and the Salsa path in step under `db_files`.
fn debug_assert_published_paths_in_step<A>(
    db: &TclDatabase,
    files: &HashMap<Uri, SourceFile, impl BuildHasher>,
    published_paths: &PublishedSourcePaths<A>,
    project_admission: fn(&A) -> (&Uri, Option<&str>),
) {
    if !cfg!(debug_assertions) {
        return;
    }
    let published = published_paths
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    debug_assert_eq!(published.len(), files.len());
    for (uri, file) in files {
        let retained = published.get(uri);
        debug_assert!(retained.is_some_and(|retained| retained.file == *file
            && file.path(db).as_deref() == project_admission(retained.admission.as_ref()).1));
    }
}

/// Retire sources while the database, live-file map and tombstones are
/// locked. Returns whether the live-file set shrank.
///
/// The projection reads the retained receipt for the debug consistency check.
#[must_use]
pub fn remove_db_sources_locked<'a, A>(
    db: &mut TclDatabase,
    files: &mut HashMap<Uri, SourceFile, impl BuildHasher>,
    tombstones: &mut HashMap<Uri, SourceFile, impl BuildHasher>,
    uris: impl IntoIterator<Item = &'a Uri>,
    published_paths: &PublishedSourcePaths<A>,
    project_admission: fn(&A) -> (&Uri, Option<&str>),
) -> bool {
    let mut membership_changed = false;
    for uri in uris {
        // Retire every URI even after the live-file set has changed.
        membership_changed = retire_db_source(
            db,
            files,
            tombstones,
            uri,
            published_paths,
            project_admission,
        ) || membership_changed;
    }
    membership_changed
}

/// Move `uri`'s live `SourceFile` handle into the tombstone map with its
/// payload released, returning whether there was one.
/// Clearing the text and cross-file evidence releases the payload and
/// invalidates the memos that read them. A later publication can reuse the
/// retained handle and set its path and dialect from the new admission.
fn retire_db_source<A>(
    db: &mut TclDatabase,
    files: &mut HashMap<Uri, SourceFile, impl BuildHasher>,
    tombstones: &mut HashMap<Uri, SourceFile, impl BuildHasher>,
    uri: &Uri,
    published_paths: &PublishedSourcePaths<A>,
    project_admission: fn(&A) -> (&Uri, Option<&str>),
) -> bool {
    let Some(file) = files.remove(uri) else {
        return false;
    };
    published_paths
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(uri);
    clear_retired_source(db, file);
    tombstones.insert(uri.clone(), file);
    debug_assert_published_paths_in_step(db, files, published_paths, project_admission);
    true
}

/// Store the current analysis bytes and path in an existing or new input.
///
/// Retired inputs can be reused across delete and recreate cycles. A newly
/// admitted file can start with the published class factories so its first
/// analysis and workspace index see the same project evidence as its peers.
#[must_use]
pub fn replace_source_input(
    db: &mut TclDatabase,
    previous: Option<SourceFile>,
    text: &str,
    dialect: &str,
    analyser_path: Option<&str>,
    factory_seed: Option<&Arc<ClassFactoryIndex>>,
) -> SourceFile {
    let text = tcl_lexer::normalise_lone_cr(text).into_owned();
    let path = analyser_path.map(str::to_owned);
    let file = if let Some(file) = previous {
        file.set_path(db).to(path);
        file.set_text(db).to(text);
        file.set_dialect(db).to(dialect.to_owned());
        file
    } else {
        SourceFile::new(db, text, dialect.to_owned(), path)
    };
    if let Some(seed) = factory_seed {
        file.set_workspace_class_factories(db)
            .to(Some(Arc::clone(seed)));
    }
    file
}

/// Release the payload of a source that is no longer a project member.
pub fn clear_retired_source(db: &mut TclDatabase, file: SourceFile) {
    file.set_text(db).to(String::new());
    file.set_external_call_sites(db).to(None);
}

/// Find the broadest factory index currently published in the project.
///
/// During propagation, different members can still carry different
/// generations. The broadest index seeds incoming sources until convergence.
#[must_use]
pub fn published_class_factories(
    db: &TclDatabase,
    files: impl Iterator<Item = SourceFile>,
) -> Option<Arc<ClassFactoryIndex>> {
    files
        .filter_map(|file| file.workspace_class_factories(db).clone())
        .max_by_key(|index| index.len())
}

/// Check whether a captured provider still has its tracked text and dialect.
#[must_use]
pub fn matches_source_input(db: &TclDatabase, file: SourceFile, text: &str, dialect: &str) -> bool {
    file.text(db).as_str() == text && file.dialect(db) == dialect
}
