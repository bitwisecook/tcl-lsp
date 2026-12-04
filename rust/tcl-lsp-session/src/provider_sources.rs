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

//! Database-backed source evidence for configured package providers.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::path::PathBuf;
use std::sync::Arc;

use ls_types::Uri;
use tcl_model::class_factories::{ClassFactoryIndex, SubclassProvidedMethods};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::OverlayMiss;
use tokio::sync::Mutex;

use crate::analyser_inputs::StandaloneAnalyserInputs;
use crate::db_state::TrackedSourceReceipt;
use crate::source_inputs::{PublishedSourcePaths, matches_source_input, published_class_factories};
use crate::tracked_locks::TrackedMutex;
use tcl_session::dialects::longest_folder_match;

/// Source evidence copied from one locked session database read.
pub enum ProviderDbSource {
    Indexed {
        receipt: TrackedSourceReceipt,
        text: Arc<str>,
        dialect: String,
        input: Result<Arc<ResolvedAnalysisInput>, OverlayMiss>,
        analyser_path: Option<String>,
    },
    Disk,
}

/// Configured provider row with settings and project evidence from one capture.
pub struct ProviderDbRow {
    pub path: PathBuf,
    pub uri: Uri,
    pub settings: Arc<StandaloneAnalyserInputs<HashSet<String>>>,
    pub factories: Option<Arc<ClassFactoryIndex>>,
    pub subclasses: Option<Arc<SubclassProvidedMethods>>,
    pub source: ProviderDbSource,
}

/// The session handles a provider read needs, retaining their existing owners.
pub struct ProviderDbSources<'a> {
    pub db: &'a Arc<TrackedMutex<tcl_lsp_db::TclDatabase>>,
    pub files: &'a Arc<TrackedMutex<HashMap<Uri, tcl_lsp_db::SourceFile>>>,
    pub global: &'a Arc<Mutex<tcl_lsp_db::AnalyserConfig>>,
    pub folders: &'a Arc<Mutex<Vec<(Uri, tcl_lsp_db::AnalyserConfig)>>>,
}

impl ProviderDbSources<'_> {
    /// Copy provider evidence with configuration locks released before DB/files.
    pub async fn capture<A>(
        &self,
        paths: impl IntoIterator<Item = (PathBuf, Uri)>,
        published_paths: &PublishedSourcePaths<A>,
    ) -> (
        Vec<ProviderDbRow>,
        HashMap<Uri, (TrackedSourceReceipt, Arc<A>)>,
    ) {
        let folders = self.folders.lock().await.clone();
        let global = *self.global.lock().await;
        let source_admissions = published_paths
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .map(|(uri, published)| {
                (
                    uri.clone(),
                    (
                        TrackedSourceReceipt::from(published.file),
                        Arc::clone(&published.admission),
                    ),
                )
            })
            .collect();
        let db = self.db.lock().await;
        let files = self.files.lock().await;
        let factories = published_class_factories(&db, files.values().copied());
        let mut settings = HashMap::new();
        let rows = paths
            .into_iter()
            .map(|(path, uri)| {
                let config = longest_folder_match(
                    uri.as_str(),
                    folders
                        .iter()
                        .map(|(folder, config)| (folder.as_str(), config)),
                )
                .copied()
                .unwrap_or(global);
                let settings = Arc::clone(settings.entry(config).or_insert_with(|| {
                    Arc::new(StandaloneAnalyserInputs::from_db_config(config, &*db))
                }));
                let (source, factories, subclasses) = if let Some(&file) = files.get(&uri) {
                    (
                        ProviderDbSource::Indexed {
                            receipt: TrackedSourceReceipt::from(file),
                            text: Arc::from(file.text(&*db).as_str()),
                            dialect: file.dialect(&*db).clone(),
                            input: tcl_lsp_db::document_analysis_input(&*db, file, config),
                            analyser_path: file.path(&*db).clone(),
                        },
                        file.workspace_class_factories(&*db).clone(),
                        file.workspace_subclass_methods(&*db).clone(),
                    )
                } else {
                    (ProviderDbSource::Disk, factories.clone(), None)
                };
                ProviderDbRow {
                    path,
                    uri,
                    settings,
                    factories,
                    subclasses,
                    source,
                }
            })
            .collect();
        (rows, source_admissions)
    }
}

/// Check a retained indexed provider against guards the host already holds.
#[must_use]
pub fn provider_source_is_current(
    db: &tcl_lsp_db::TclDatabase,
    files: &HashMap<Uri, tcl_lsp_db::SourceFile, impl BuildHasher>,
    uri: &Uri,
    receipt: TrackedSourceReceipt,
    text: &str,
    dialect: &str,
) -> bool {
    files
        .get(uri)
        .is_some_and(|file| receipt.matches_file(*file))
        && matches_source_input(db, receipt.into_db_file(), text, dialect)
}
