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
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, Mutex};

use ls_types::Uri;
use salsa::Setter as _;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lsp_db::{SourceFile, TclDatabase};
use tcl_model::class_factories::ClassFactoryIndex;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;
use tcl_registry::model::OverlayMiss;

use crate::db_state::DbState;

/// A live database source paired with the receipt used to publish its path.
#[derive(Clone)]
pub struct PublishedSourcePath<A> {
    /// The live handle stored in the database's URI map.
    pub file: SourceFile,
    /// The checked path receipt retained for source readers.
    pub admission: Arc<A>,
}

/// The admission map paired with the database's live-file map.
pub type PublishedSourcePaths<A, S = RandomState> = Mutex<HashMap<Uri, PublishedSourcePath<A>, S>>;

/// A live file has no matching retained path receipt.
#[derive(Debug)]
pub struct PublishedSourcePathUnavailable;

impl DbState {
    /// Read the receipt paired with the live file, if the URI has a live file.
    ///
    /// # Errors
    /// Returns an error if the live file and the retained receipt disagree.
    pub async fn published_source_path<A: Send + Sync>(
        &self,
        uri: &Uri,
        published_paths: &PublishedSourcePaths<A, impl BuildHasher>,
    ) -> Result<Option<Arc<A>>, PublishedSourcePathUnavailable> {
        // Writers keep both maps in step under db_files. Pair them without
        // waiting for the database or retaining either guard for path validation.
        let files = self.db_files.lock().await;
        let Some(file) = files.get(uri) else {
            return Ok(None);
        };
        let paths = published_paths
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let retained = paths
            .get(uri)
            .filter(|retained| retained.file == *file)
            .ok_or(PublishedSourcePathUnavailable)?;
        Ok(Some(Arc::clone(&retained.admission)))
    }
}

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

/// Why an actual package provider could not supply its source inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderSourceUnavailable {
    /// The capture contains no source mapping for this path.
    MissingMapping,
    /// The source store could not read the captured file.
    MissingSource,
    /// The configured registry overlay is unavailable.
    Overlay(OverlayMiss),
    /// The inventory no longer matches its retained analysis input.
    SourceCurrency,
    /// The package resolver has advanced beyond the capture.
    ResolverChanged,
    /// The original selected resource cannot supply its old provider schema
    /// to a hypothetical-source report. No proposal provider overlay is issued.
    ProposalSelectedSource,
    /// `SourceStore` supplies no retained byte-version lease for this disk input.
    ProposalDiskSource,
}

/// Actual provider text and the analysis performed under its checked input.
pub struct ProviderSourceInventory {
    /// The provider bytes as presented to analysis.
    pub text: Arc<str>,
    /// The provider analysis input, including its resolved registry.
    pub input: Arc<ResolvedAnalysisInput>,
    /// The checked structural analysis of the provider text.
    pub analysis: AnalysisResult,
}

impl ProviderSourceInventory {
    /// Check that analysis still carries this source image and input.
    #[must_use]
    pub fn is_current(&self) -> bool {
        self.analysis.resolved_input.as_ref() == Some(self.input.as_ref())
            && self.analysis.matches_original_source_image(
                &tcl_lexer::SourceImage::document(&self.text),
                self.input.lexer_config(),
            )
    }
}

/// A configured provider inventory or its captured refusal.
pub type ProviderInventoryResult = Result<Arc<ProviderSourceInventory>, ProviderSourceUnavailable>;

/// Project the original command declarations in a checked source analysis.
#[must_use]
pub fn defined_original_commands_from_analysis(
    text: &str,
    result: &AnalysisResult,
) -> Vec<tcl_binding::signature_scan::scope::SignatureSourceCommand> {
    let Some(input) = result.resolved_input.as_ref() else {
        return Vec::new();
    };
    if !result.matches_original_source_image(
        &tcl_lexer::SourceImage::document(text),
        input.lexer_config(),
    ) {
        return Vec::new();
    }
    let inventory =
        tcl_binding::registry_invocation::source_structure::source_procedure_publications(
            text, result,
        );
    let mut procedures = inventory.as_ref().map_or_else(
        || {
            result
                .original_procedure_declarations()
                .map(|record| record.name().clone())
                .collect::<Vec<_>>()
        },
        |inventory| {
            inventory
                .candidates(result.original_procedure_declarations())
                .into_iter()
                .map(|candidate| candidate.source_name())
                .collect()
        },
    );
    if let Some(inventory) =
        tcl_binding::registry_invocation::source_structure::source_class_publications(text, result)
    {
        procedures.extend(
            inventory
                .candidates(result)
                .into_iter()
                .filter_map(|candidate| candidate.source_name()),
        );
    }
    procedures
}

/// Borrow the complete checked Logical reporting owner. Immutable structural
/// store currency is separate from its retained availability and lexer; a
/// nominal profile supplies neither original input nor Native source advice.
#[must_use]
pub fn workspace_reporting_context<'a>(
    analysis: &'a AnalysisResult,
    registry: &CommandRegistry,
) -> Option<&'a tcl_registry::model::ContextRegistry> {
    if !analysis.allows_lexical_declaration_advice() {
        return None;
    }
    let input = analysis.resolved_input.as_ref()?;
    let context = input.borrowed_context_registry();
    let image = analysis.retained_command_realm()?.original_source_image()?;
    let config = analysis.body_lexer_config?;
    if context.commands().snapshot().semantic_key() != registry.snapshot().semantic_key()
        || !analysis.matches_original_source_image(image, config)
    {
        return None;
    }
    Some(context)
}
