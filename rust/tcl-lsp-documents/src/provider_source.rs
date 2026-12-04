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

//! Each package implementation keeps its own configured source owner.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ls_types::Uri;
use tcl_lsp_session::{
    analyser_inputs::StandaloneAnalyserInputs,
    dialect_state::{DialectState, merged_folder_dialect_overrides, session_dialect_from},
    source_inputs::{
        ProviderInventoryResult, ProviderSourceInventory, ProviderSourceUnavailable,
        PublishedSourcePath, PublishedSourcePaths, matches_source_input, published_class_factories,
    },
    tracked_locks::TrackedMutex,
    workspace_state::PackageResolver,
};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::OverlayMiss;
use tcl_session::dialects::longest_folder_match;
use tcl_source_store::SourceStore;
use tokio::sync::{Mutex, RwLock};

use crate::document_state::{DocumentPublication, DocumentState};
use crate::path_admission::{DocumentPathAdmission, canonical_file_uri};

/// The source and its open-buffer and URI generations for library publication.
pub struct LibraryPublicationSource<Dependencies> {
    pub uri: Uri,
    pub document: DocumentState<Dependencies>,
    pub open_revision: Option<u64>,
    pub uri_generation: u64,
}

impl<Dependencies: Clone> LibraryPublicationSource<Dependencies> {
    /// Confirm the retained source still matches the indexed open document.
    #[must_use]
    pub fn matches_open_documents(
        &self,
        documents: &HashMap<Uri, DocumentState<Dependencies>, impl BuildHasher>,
    ) -> bool {
        match self.open_revision {
            Some(revision) => documents.get(&self.uri).is_some_and(|current| {
                let current = current.clone().normalised_for_analysis();
                current.publication == DocumentPublication::Indexed
                    && !current.backing_file_deleted
                    && current.revision == revision
                    && current.version == self.document.version
                    && current.text == self.document.text
                    && current.dialect == self.document.dialect
                    && current.dialect_resolution_generation
                        == self.document.dialect_resolution_generation
                    && current.resolved_dialect_generation
                        == self.document.resolved_dialect_generation
            }),
            None => !documents.contains_key(&self.uri),
        }
    }
}

/// The host's closed-file dialect selection for a URI under captured settings.
pub type ClosedProviderDialect = fn(&Uri, &str, Option<&str>, &[(Uri, String)], &str) -> String;

#[derive(Clone)]
struct ProviderDialectInputs {
    document_overrides: Arc<HashMap<String, String>>,
    folders: Vec<(Uri, String)>,
    default: String,
    resolve_closed_dialect: ClosedProviderDialect,
}

/// The session's dialect settings, read when a provider capture runs rather
/// than when its diagnostics run is scheduled.
#[derive(Clone)]
pub struct ProviderDialectSources<Config> {
    document_overrides: Arc<Mutex<HashMap<String, String>>>,
    folder_dialects: Arc<Mutex<Vec<(Uri, String)>>>,
    folder_configs: Arc<Mutex<Vec<(Uri, Config)>>>,
    session_override: Arc<Mutex<Option<String>>>,
    default_dialect: Arc<Mutex<String>>,
    configured_dialect: fn(&Config) -> Option<&str>,
    resolve_closed_dialect: ClosedProviderDialect,
}

impl<Config> ProviderDialectSources<Config> {
    /// Retain live settings handles and the host's dialect projections.
    #[must_use]
    pub fn new(
        dialects: &DialectState,
        folder_configs: &Arc<Mutex<Vec<(Uri, Config)>>>,
        configured_dialect: fn(&Config) -> Option<&str>,
        resolve_closed_dialect: ClosedProviderDialect,
    ) -> Self {
        Self {
            document_overrides: Arc::clone(&dialects.document_dialect_overrides),
            folder_dialects: Arc::clone(&dialects.folder_dialects),
            folder_configs: Arc::clone(folder_configs),
            session_override: Arc::clone(&dialects.session_dialect_override),
            default_dialect: Arc::clone(&dialects.default_dialect),
            configured_dialect,
            resolve_closed_dialect,
        }
    }

    async fn capture(&self) -> ProviderDialectInputs {
        let document_overrides = self.document_overrides.lock().await.clone();
        ProviderDialectInputs {
            document_overrides: Arc::new(document_overrides),
            folders: merged_folder_dialect_overrides(
                &self.folder_dialects,
                &self.folder_configs,
                self.configured_dialect,
            )
            .await,
            default: session_dialect_from(&self.session_override, &self.default_dialect).await,
            resolve_closed_dialect: self.resolve_closed_dialect,
        }
    }
}

impl ProviderDialectInputs {
    fn dialect(&self, uri: &Uri, source: &str, target: Option<tcl_dialect::TclVersion>) -> String {
        // The resolver's release pin is independent of the provider's own
        // document, source and folder dialect choices.
        (self.resolve_closed_dialect)(
            uri,
            source,
            self.document_overrides
                .get(uri.as_str())
                .map(String::as_str),
            &self.folders,
            target.map_or(self.default.as_str(), |version| {
                version.dialect_profile_name()
            }),
        )
    }
}

/// Live document publication and configuration handles for a provider capture.
pub struct ProviderCaptureInputs<'a, Config> {
    pub db: &'a Arc<TrackedMutex<tcl_lsp_db::TclDatabase>>,
    pub files: &'a Arc<TrackedMutex<HashMap<Uri, tcl_lsp_db::SourceFile>>>,
    pub global: &'a Arc<Mutex<tcl_lsp_db::AnalyserConfig>>,
    pub folders: &'a Arc<Mutex<Vec<(Uri, tcl_lsp_db::AnalyserConfig)>>>,
    pub store: &'a Arc<dyn SourceStore>,
    pub source_path_admissions: &'a PublishedSourcePaths<DocumentPathAdmission>,
    pub dialects: &'a ProviderDialectSources<Config>,
    pub proposal: Option<&'a ProposalProviderSources>,
}

type ProviderSettings = StandaloneAnalyserInputs<HashSet<String>>;

enum ProviderSource {
    Indexed {
        file: tcl_lsp_db::SourceFile,
        text: Arc<str>,
        dialect: String,
        input: Result<Arc<ResolvedAnalysisInput>, OverlayMiss>,
    },
    Disk,
}

struct ProviderRow {
    uri: Uri,
    settings: Arc<ProviderSettings>,
    factories: Option<Arc<tcl_model::class_factories::ClassFactoryIndex>>,
    subclasses: Option<Arc<tcl_model::class_factories::SubclassProvidedMethods>>,
    source: ProviderSource,
    admission: Option<Arc<DocumentPathAdmission>>,
}

type InventoryCache = HashMap<(PathBuf, Option<tcl_dialect::TclVersion>), ProviderInventoryResult>;

/// One capture of the actual configured sources for the package resolver.
pub struct ConfiguredProviderSources {
    resolver_revision: u64,
    rows: HashMap<PathBuf, ProviderRow>,
    store: Arc<dyn SourceStore>,
    dialects: ProviderDialectInputs,
    inventories: std::sync::Mutex<InventoryCache>,
    proposal_selected: Option<ProposalProviderSelection>,
    proposal_captures: Option<std::sync::Weak<ProviderCaptureLedger>>,
}

#[derive(Clone)]
struct ProposalProviderSelection {
    uri: Uri,
    file: tcl_lsp_db::SourceFile,
    admission: Arc<DocumentPathAdmission>,
}

type ProviderCaptureLedger = std::sync::Mutex<Vec<Arc<ConfiguredProviderSources>>>;

/// Request-local original source dependency ledger. A capture is retained
/// before any inventory can be consumed, including recovery and cache hits.
/// Selected-resource providers remain unavailable without a proposal overlay.
pub struct ProposalProviderSources {
    selected: ProposalProviderSelection,
    captures: Arc<ProviderCaptureLedger>,
}

impl ProposalProviderSources {
    /// Track the captures consumed by a proposal for an admitted resource.
    #[must_use]
    pub fn new(
        uri: Uri,
        file: tcl_lsp_db::SourceFile,
        admission: Arc<DocumentPathAdmission>,
    ) -> Option<Self> {
        (admission.uri() == &uri).then_some(Self {
            selected: ProposalProviderSelection {
                uri,
                file,
                admission,
            },
            captures: Arc::new(std::sync::Mutex::new(Vec::new())),
        })
    }

    fn retain(&self, sources: &Arc<ConfiguredProviderSources>) {
        self.captures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::clone(sources));
    }
}

/// All actual source captures consumed by one deep report and its base passes.
/// Original external receipts remain separate from hypothetical source input.
pub struct ConfiguredProviderSourceReport {
    captures: Vec<Arc<ConfiguredProviderSources>>,
    capture_failure: Option<ProviderSourceUnavailable>,
}

impl ConfiguredProviderSourceReport {
    /// Collect the captures used by a deep report and its proposal, if any.
    #[must_use]
    pub fn from_capture(deep: Arc<ConfiguredProviderSources>) -> Self {
        let snapshot = deep
            .proposal_captures
            .as_ref()
            .map(|retained| {
                let ledger = retained
                    .upgrade()
                    .ok_or(ProviderSourceUnavailable::SourceCurrency)?;
                let captures = ledger
                    .lock()
                    .map_err(|_| ProviderSourceUnavailable::SourceCurrency)?
                    .clone();
                Ok::<_, ProviderSourceUnavailable>(captures)
            })
            .transpose();
        let (mut captures, capture_failure) = match snapshot {
            Ok(Some(captures)) => (captures, None),
            Ok(None) => (Vec::new(), None),
            Err(error) => (Vec::new(), Some(error)),
        };
        if !captures.iter().any(|capture| Arc::ptr_eq(capture, &deep)) {
            captures.push(deep);
        }
        Self {
            captures,
            capture_failure,
        }
    }

    /// Original provider failure, independently of currentness. Missing source
    /// or unsupported proposal inputs cannot be reported as completed empty.
    #[must_use]
    pub fn source_failure(&self) -> Option<ProviderSourceUnavailable> {
        self.capture_failure.clone().or_else(|| {
            self.captures
                .iter()
                .find_map(|capture| match capture.inventories.lock() {
                    Ok(inventories) => inventories
                        .values()
                        .find_map(|result| result.as_ref().err().cloned()),
                    Err(_) => Some(ProviderSourceUnavailable::SourceCurrency),
                })
        })
    }

    #[must_use]
    pub fn is_current(&self, resolver: &PackageResolver) -> bool {
        self.capture_failure.is_none()
            && self
                .captures
                .iter()
                .all(|capture| capture.is_current(resolver))
    }

    #[must_use]
    pub fn proposal_is_current(
        &self,
        resolver: &PackageResolver,
        db: &tcl_lsp_db::TclDatabase,
        files: &HashMap<Uri, tcl_lsp_db::SourceFile, impl BuildHasher>,
        published: &HashMap<Uri, PublishedSourcePath<DocumentPathAdmission>, impl BuildHasher>,
    ) -> bool {
        self.capture_failure.is_none()
            && self
                .captures
                .iter()
                .all(|capture| capture.proposal_is_current(resolver, db, files, published))
    }

    #[must_use]
    pub fn proposal_admissions(
        &self,
    ) -> Option<Vec<(Uri, tcl_lsp_db::SourceFile, Arc<DocumentPathAdmission>)>> {
        if self.capture_failure.is_some() {
            return None;
        }
        let mut admissions = Vec::new();
        for capture in &self.captures {
            admissions.extend(capture.proposal_admissions()?);
        }
        Some(admissions)
    }
}

impl<Config> ProviderCaptureInputs<'_, Config> {
    /// Capture the inputs for all configured provider paths when needed.
    pub async fn capture(
        &self,
        resolver: &Arc<RwLock<PackageResolver>>,
        needed: bool,
    ) -> Arc<ConfiguredProviderSources> {
        let (resolver_revision, paths) = {
            let resolver = resolver.read().await;
            (
                resolver.revision(),
                needed.then(|| resolver.provider_source_files()),
            )
        };
        let dialects = self.dialects.capture().await;
        if !needed {
            return self.retain_capture(resolver_revision, HashMap::new(), dialects);
        }
        let paths = paths.unwrap_or_default();
        // Configuration handles are copied before taking the DB lock. Source
        // walks and disk reads retain none of these locks or a Salsa snapshot.
        let folders = self.folders.lock().await.clone();
        let global = *self.global.lock().await;
        let source_admissions: HashMap<_, _> = {
            let published = self
                .source_path_admissions
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            published
                .iter()
                .map(|(uri, published)| {
                    (
                        uri.clone(),
                        (published.file, Arc::clone(&published.admission)),
                    )
                })
                .collect()
        };
        let rows = {
            let db = self.db.lock().await;
            let files = self.files.lock().await;
            let factories = published_class_factories(&db, files.values().copied());
            let mut settings = HashMap::new();
            paths
                .into_iter()
                .filter_map(|path| {
                    let uri = canonical_file_uri(&path)?;
                    let config = longest_folder_match(
                        uri.as_str(),
                        folders
                            .iter()
                            .map(|(folder, config)| (folder.as_str(), config)),
                    )
                    .copied()
                    .unwrap_or(global);
                    let settings = Arc::clone(settings.entry(config).or_insert_with(|| {
                        Arc::new(ProviderSettings::from_db_config(config, &*db))
                    }));
                    let (source, factories, subclasses) = if let Some(&file) = files.get(&uri) {
                        (
                            ProviderSource::Indexed {
                                file,
                                text: Arc::from(file.text(&*db).as_str()),
                                dialect: file.dialect(&*db).clone(),
                                input: tcl_lsp_db::document_analysis_input(&*db, file, config),
                            },
                            file.workspace_class_factories(&*db).clone(),
                            file.workspace_subclass_methods(&*db).clone(),
                        )
                    } else {
                        (ProviderSource::Disk, factories.clone(), None)
                    };
                    let admission = match &source {
                        ProviderSource::Indexed { file, .. } => source_admissions
                            .get(&uri)
                            .filter(|(published_file, admission)| {
                                published_file == file
                                    && admission
                                        .path()
                                        .is_some_and(|selected| selected == path.as_path())
                                    && file.path(&*db).as_deref() == admission.analyser_path()
                            })
                            .map(|(_, admission)| Arc::clone(admission)),
                        ProviderSource::Disk => None,
                    };
                    Some((
                        path,
                        ProviderRow {
                            uri,
                            settings,
                            factories,
                            subclasses,
                            source,
                            admission,
                        },
                    ))
                })
                .collect()
        };
        self.retain_capture(resolver_revision, rows, dialects)
    }

    fn retain_capture(
        &self,
        resolver_revision: u64,
        rows: HashMap<PathBuf, ProviderRow>,
        dialects: ProviderDialectInputs,
    ) -> Arc<ConfiguredProviderSources> {
        let sources = Arc::new(ConfiguredProviderSources {
            resolver_revision,
            rows,
            store: Arc::clone(self.store),
            dialects,
            inventories: std::sync::Mutex::new(HashMap::new()),
            proposal_selected: self.proposal.map(|proposal| proposal.selected.clone()),
            proposal_captures: self
                .proposal
                .map(|proposal| Arc::downgrade(&proposal.captures)),
        });
        if let Some(proposal) = self.proposal {
            proposal.retain(&sources);
        }
        sources
    }
}

impl ConfiguredProviderSources {
    /// Whether every source inventory consulted by the report still matches
    /// its captured source/input, and the package resolver is unchanged.
    fn is_current(&self, resolver: &PackageResolver) -> bool {
        if resolver.revision() != self.resolver_revision {
            return false;
        }
        let inventories = match self.inventories.lock() {
            Ok(inventories) => inventories,
            // Ordinary original-source behavior remains separate. A proposal
            // cannot infer complete dependencies from a partially updated map.
            Err(_) if self.proposal_selected.is_some() => return false,
            Err(error) => error.into_inner(),
        };
        inventories.values().all(|inventory| {
            inventory
                .as_ref()
                .is_ok_and(|inventory| inventory.is_current())
        })
    }

    /// Strict currency predicate for proposed-source reports. Indexed
    /// providers are checked against the retained live Salsa handles and
    /// admissions. A disk provider has no byte-version lease in `SourceStore`,
    /// so a report which consumed one cannot claim currentness.
    fn proposal_is_current(
        &self,
        resolver: &PackageResolver,
        db: &tcl_lsp_db::TclDatabase,
        files: &HashMap<Uri, tcl_lsp_db::SourceFile, impl BuildHasher>,
        published: &HashMap<Uri, PublishedSourcePath<DocumentPathAdmission>, impl BuildHasher>,
    ) -> bool {
        if resolver.revision() != self.resolver_revision {
            return false;
        }
        let Ok(inventories) = self.inventories.lock() else {
            return false;
        };
        inventories.iter().all(|((path, _), result)| {
            let Ok(inventory) = result else {
                return false;
            };
            let Some(row) = self.rows.get(path) else {
                return false;
            };
            let ProviderSource::Indexed {
                file,
                text,
                dialect,
                ..
            } = &row.source
            else {
                return false;
            };
            let Some(admission) = row.admission.as_ref() else {
                return false;
            };
            let Some(current) = published.get(&row.uri) else {
                return false;
            };
            current.file == *file
                && Arc::ptr_eq(&current.admission, admission)
                && files.get(&row.uri) == Some(file)
                && matches_source_input(db, *file, text, dialect)
                && inventory.is_current()
        })
    }

    fn proposal_admissions(
        &self,
    ) -> Option<Vec<(Uri, tcl_lsp_db::SourceFile, Arc<DocumentPathAdmission>)>> {
        let inventories = self.inventories.lock().ok()?;
        inventories
            .iter()
            .map(|((path, _), result)| {
                result.as_ref().ok()?;
                let row = self.rows.get(path)?;
                let ProviderSource::Indexed { file, .. } = &row.source else {
                    return None;
                };
                Some((row.uri.clone(), *file, Arc::clone(row.admission.as_ref()?)))
            })
            .collect()
    }

    pub fn inventory(
        &self,
        path: &Path,
        target: Option<tcl_dialect::TclVersion>,
        resolver: &PackageResolver,
    ) -> ProviderInventoryResult {
        if resolver.revision() != self.resolver_revision {
            return Err(ProviderSourceUnavailable::ResolverChanged);
        }
        if self.proposal_selected.as_ref().is_some_and(|selected| {
            self.rows.get(path).is_some_and(|row| {
                row.uri == selected.uri
                    || matches!(&row.source, ProviderSource::Indexed { file, .. } if *file == selected.file)
            }) || selected.admission.path().is_some_and(|selected_path| selected_path.as_os_str() == path.as_os_str())
        }) {
            let refused = Err(ProviderSourceUnavailable::ProposalSelectedSource);
            self.inventories.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert((path.to_owned(), target), refused.clone());
            return refused;
        }
        if self.proposal_selected.is_some()
            && self
                .rows
                .get(path)
                .is_some_and(|row| matches!(row.source, ProviderSource::Disk))
        {
            let refused = Err(ProviderSourceUnavailable::ProposalDiskSource);
            self.inventories
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert((path.to_owned(), target), refused.clone());
            return refused;
        }
        let key = (path.to_owned(), target);
        if let Some(inventory) = self
            .inventories
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
        {
            return match inventory {
                Ok(inventory) if !inventory.is_current() => {
                    Err(ProviderSourceUnavailable::SourceCurrency)
                }
                result => result.clone(),
            };
        }
        let result = self.analyse(path, target);
        self.inventories
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, result.clone());
        result
    }

    fn analyse(
        &self,
        path: &Path,
        target: Option<tcl_dialect::TclVersion>,
    ) -> ProviderInventoryResult {
        let row = self
            .rows
            .get(path)
            .ok_or(ProviderSourceUnavailable::MissingMapping)?;
        let mut analyser = row
            .settings
            .as_ref()
            .clone()
            .into_analyser()
            .with_file_path(Some(path.display().to_string()))
            .with_workspace_class_factories(row.factories.clone())
            .with_workspace_subclass_methods(row.subclasses.clone());
        let (text, dialect, input) = match &row.source {
            ProviderSource::Indexed {
                text,
                dialect,
                input,
                ..
            } => (
                Arc::clone(text),
                dialect.clone(),
                input.clone().map_err(ProviderSourceUnavailable::Overlay)?,
            ),
            ProviderSource::Disk => {
                let (text, _) = self
                    .store
                    .read_source_as(path, analyser.script_encoding)
                    .map_err(|_| ProviderSourceUnavailable::MissingSource)?;
                let text: Arc<str> = Arc::from(tcl_lexer::normalise_lone_cr(&text).as_ref());
                let dialect = self.dialects.dialect(&row.uri, &text, target);
                let input = Arc::new(
                    analyser
                        .prepare_analysis_input(&dialect)
                        .map_err(ProviderSourceUnavailable::Overlay)?,
                );
                (text, dialect, input)
            }
        };
        let analysis = analyser
            .with_resolved_input(input.as_ref().clone())
            .structure_only()
            .analyse(&text, &dialect);
        if analysis.resolved_input.as_ref() != Some(input.as_ref())
            || !analysis.matches_original_source_image(
                &tcl_lexer::SourceImage::document(&text),
                input.lexer_config(),
            )
        {
            return Err(ProviderSourceUnavailable::SourceCurrency);
        }
        Ok(Arc::new(ProviderSourceInventory {
            text,
            input,
            analysis,
        }))
    }
}

/// Inventory access through the provider capture supplied by the caller.
pub enum ProviderSourceAccess<'a> {
    Supplied(&'a ConfiguredProviderSources),
}

impl ProviderSourceAccess<'_> {
    pub fn inventory(
        &self,
        path: &Path,
        target: Option<tcl_dialect::TclVersion>,
        resolver: &PackageResolver,
    ) -> ProviderInventoryResult {
        match self {
            Self::Supplied(sources) => sources.inventory(path, target, resolver),
        }
    }
}
