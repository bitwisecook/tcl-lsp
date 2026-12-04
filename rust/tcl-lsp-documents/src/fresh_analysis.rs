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

//! Fresh analysis of admitted documents and their original source regions.

use std::hash::BuildHasher;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ls_types::Uri;
use tcl_binding::command_binding::{OriginalSourceConditionalRegion, OriginalSourcePointEntry};
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
use tcl_compiler::unit_scope::CallSiteEvidence;
use tcl_lsp_session::Session;
use tcl_lsp_session::analysis_cooperation::{AnalysisCooperation, TransportProgress};
use tcl_lsp_session::fresh_analysis_cache::{
    FreshAnalyserInputs, FreshAnalysisCache, FreshAnalysisKey,
};
use tcl_lsp_session::rt;
use tcl_lsp_session::source_inputs::PublishedSourcePaths;
use tcl_model::analysis_control::{AnalysisControl, AnalysisInterrupted};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::OverlayMiss;
use tcl_source_store::SourceStore;

use crate::document_state::DocumentState;
use crate::path_admission::{
    DocumentPathAdmission, DocumentPathLookupError, DocumentPathUnavailable,
    document_path_admission, published_document_path_admission,
};

/// Failure to analyse the supplied source.
#[derive(Debug)]
pub enum FreshAnalysisError {
    Path(DocumentPathLookupError),
    Worker { uri: Uri },
}

impl From<DocumentPathLookupError> for FreshAnalysisError {
    fn from(error: DocumentPathLookupError) -> Self {
        Self::Path(error)
    }
}

impl From<DocumentPathUnavailable> for FreshAnalysisError {
    fn from(error: DocumentPathUnavailable) -> Self {
        Self::Path(error.into())
    }
}

/// Resolve analysis for the supplied source and dialect, reusing a tracked result
/// only while its publication and source inputs are current.
///
/// The shared source can go straight to the fallback worker without a copy.
///
/// # Errors
/// Returns a path refusal, an unavailable published path or a failed worker join.
pub async fn analysis_for<D: Send + Sync, P>(
    session: &Session<
        DocumentState<D>,
        P,
        FreshAnalysisCache<DocumentPathAdmission, FreshAnalysisSeed>,
    >,
    published_paths: &PublishedSourcePaths<DocumentPathAdmission, impl BuildHasher>,
    inputs_epoch: &AtomicU64,
    cooperation: Option<&Arc<AnalysisCooperation>>,
    uri: &Uri,
    text: Arc<str>,
    dialect: String,
) -> Result<Arc<AnalysisResult>, FreshAnalysisError> {
    let store = session.store.as_ref();
    let admission = document_path_admission(
        &session.documents,
        &session.database,
        published_paths,
        store,
        uri,
    )
    .await?;
    let sidecar_revision = session.published_sidecar_revision();
    let epoch = inputs_epoch.load(Ordering::Acquire);
    if let Some(sidecar_revision) = sidecar_revision
        && let Some(cached) = session.cached_analysis(uri).await
    {
        let published =
            published_document_path_admission(&session.database, published_paths, store, uri)
                .await?
                .ok_or_else(|| DocumentPathLookupError::PublishedPathUnavailable {
                    uri: uri.clone(),
                })?;
        if published.as_ref() != admission.as_ref() {
            return Err(
                DocumentPathLookupError::PublishedPathUnavailable { uri: uri.clone() }.into(),
            );
        }
        admission.check_for(uri, store)?;
        let mut driver = fresh_analysis_driver(session, inputs_epoch, admission).await;
        if let Ok(input) = driver.prepare_analysis_input(&dialect) {
            let generation = session.workspace.class_factory_generation.read().await;
            if epoch == driver.analyser_inputs_epoch()
                && inputs_epoch.load(Ordering::Acquire) == driver.analyser_inputs_epoch()
                && *generation == driver.class_factory_generation()
                && session
                    .fresh_analysis_cache
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .published_revision_is_current(&sidecar_revision)
                && cached.resolved_input.as_ref() == Some(&input)
                && cached.accepts_source_analyser_settings(
                    &text,
                    input.borrowed_context_registry().commands().facts(),
                    driver.analyser(),
                )
            {
                driver.check_for(uri)?;
                return Ok(cached);
            }
        }
    }
    Ok(fresh_analysis_seed(
        session,
        published_paths,
        inputs_epoch,
        cooperation,
        uri,
        text,
        dialect,
    )
    .await?
    .analysis)
}

/// Reuse or compute fresh analysis without taking a Salsa snapshot.
///
/// A newer edit can publish while a cold index seed is still running.
///
/// # Errors
/// Returns a path refusal, an unavailable published path or a failed worker join.
pub async fn fresh_analysis_seed<D: Send + Sync, P>(
    session: &Session<
        DocumentState<D>,
        P,
        FreshAnalysisCache<DocumentPathAdmission, FreshAnalysisSeed>,
    >,
    published_paths: &PublishedSourcePaths<DocumentPathAdmission, impl BuildHasher>,
    inputs_epoch: &AtomicU64,
    cooperation: Option<&Arc<AnalysisCooperation>>,
    uri: &Uri,
    text: Arc<str>,
    dialect: String,
) -> Result<FreshAnalysisSeed, FreshAnalysisError> {
    let store = session.store.as_ref();
    loop {
        let sidecar_revision = session.sidecar_revision();
        let path_admission = document_path_admission(
            &session.documents,
            &session.database,
            published_paths,
            store,
            uri,
        )
        .await?;
        let mut driver = fresh_analysis_driver(session, inputs_epoch, path_admission).await;
        let resolved_input = driver.prepare_analysis_input(&dialect).ok();
        if let Some(input) = &resolved_input {
            driver = driver.with_resolved_input(input.clone());
        }
        let key = FreshAnalysisKey {
            text: Arc::clone(&text),
            dialect: dialect.clone(),
            path_admission: Arc::clone(driver.path_admission()),
            analyser_inputs_epoch: driver.analyser_inputs_epoch(),
            class_factory_generation: driver.class_factory_generation(),
            inputs: driver.inputs().clone(),
            resolved_input,
        };
        let cached = key.resolved_input.as_ref().and_then(|_| {
            session
                .fresh_analysis_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(uri, &key)
        });
        let reused = cached.is_some();
        let seed = if let Some(mut seed) = cached {
            seed.path_admission = Arc::clone(&key.path_admission);
            seed.path_admission.check_current(store)?;
            seed
        } else {
            let original_uri = uri.clone();
            let source = Arc::clone(&text);
            let dialect = dialect.clone();
            if let Some(cooperation) = cooperation {
                let ticket = cooperation.ticket();
                let control = cooperation.control();
                let attempt = rt::spawn_blocking(move || {
                    driver.analyse_controlled(&source, &dialect, control)
                })
                .await
                .map_err(|_| FreshAnalysisError::Worker { uri: original_uri })?;
                if let Ok(seed) = attempt {
                    seed?
                } else {
                    if cooperation.wait_after(ticket).await == TransportProgress::Stopped {
                        // The transport owns terminal completion.
                        return std::future::pending().await;
                    }
                    continue;
                }
            } else {
                rt::spawn_blocking(move || driver.analyse(&source, &dialect, None))
                    .await
                    .map_err(|_| FreshAnalysisError::Worker { uri: original_uri })??
            }
        };
        seed.path_admission.check_for(uri, store)?;
        if !fresh_seed_inputs_are_current(session, inputs_epoch, &seed).await {
            continue;
        }
        seed.path_admission.check_for(uri, store)?;
        let mut cache = session
            .fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !cache.is_current(&sidecar_revision) {
            continue;
        }
        if !reused && key.resolved_input.is_some() {
            cache.insert(uri, key, seed.clone());
        }
        return Ok(seed);
    }
}

/// Bind fresh analyser inputs captured by Session to a checked path.
pub async fn fresh_analysis_driver<D, P, C>(
    session: &Session<D, P, C>,
    inputs_epoch: &AtomicU64,
    path_admission: Arc<DocumentPathAdmission>,
) -> Box<FreshAnalysisDriver> {
    let snapshot = session
        .capture_fresh_analyser(path_admission.uri(), inputs_epoch)
        .await;
    Box::new(FreshAnalysisDriver::new(
        path_admission,
        Arc::clone(&session.store),
        snapshot.analyser,
        snapshot.analyser_inputs_epoch,
        snapshot.class_factory_generation,
        snapshot.cache_inputs,
    ))
}

/// Check the analyser-input epoch and factory generation used to compute a seed.
pub async fn fresh_seed_inputs_are_current<D, P, C>(
    session: &Session<D, P, C>,
    inputs_epoch: &AtomicU64,
    seed: &FreshAnalysisSeed,
) -> bool {
    let generation = session.workspace.class_factory_generation.read().await;
    inputs_epoch.load(Ordering::Acquire) == seed.analyser_inputs_epoch
        && *generation == seed.class_factory_generation
}

/// Analysis and its path and configuration receipts for host publication.
#[derive(Clone)]
pub struct FreshAnalysisSeed {
    pub path_admission: Arc<DocumentPathAdmission>,
    pub analysis: Arc<AnalysisResult>,
    pub analyser_inputs_epoch: u64,
    pub class_factory_generation: u64,
}

/// A configured fresh analyser that checks admission around source computation.
pub struct FreshAnalysisDriver {
    path_admission: Arc<DocumentPathAdmission>,
    source_store: Arc<dyn SourceStore>,
    analyser: Analyser,
    analyser_inputs_epoch: u64,
    class_factory_generation: u64,
    /// The configured inputs `analyser` was built from, for the
    /// fresh-analysis cache key.
    inputs: FreshAnalyserInputs,
}

impl FreshAnalysisDriver {
    /// Bind a configured analyser to the admitted document and its input revision.
    #[must_use]
    pub fn new(
        path_admission: Arc<DocumentPathAdmission>,
        source_store: Arc<dyn SourceStore>,
        analyser: Analyser,
        analyser_inputs_epoch: u64,
        class_factory_generation: u64,
        inputs: FreshAnalyserInputs,
    ) -> Self {
        let analyser = analyser.with_file_path(path_admission.analyser_path().map(str::to_owned));
        Self {
            path_admission,
            source_store,
            analyser,
            analyser_inputs_epoch,
            class_factory_generation,
            inputs,
        }
    }

    #[must_use]
    pub fn path_admission(&self) -> &Arc<DocumentPathAdmission> {
        &self.path_admission
    }

    #[must_use]
    pub fn analyser_inputs_epoch(&self) -> u64 {
        self.analyser_inputs_epoch
    }

    #[must_use]
    pub fn class_factory_generation(&self) -> u64 {
        self.class_factory_generation
    }

    #[must_use]
    pub fn inputs(&self) -> &FreshAnalyserInputs {
        &self.inputs
    }

    /// Inspect the configured analyser for source settings and script encoding.
    #[must_use]
    pub fn analyser(&self) -> &Analyser {
        &self.analyser
    }

    /// Check the receipt against its store before reading a disk source.
    pub fn check_for(&self, uri: &Uri) -> Result<(), DocumentPathUnavailable> {
        self.path_admission
            .check_for(uri, self.source_store.as_ref())
    }

    /// Resolve the editing input without walking the document.
    pub fn prepare_analysis_input(
        &mut self,
        dialect: &str,
    ) -> Result<ResolvedAnalysisInput, OverlayMiss> {
        self.analyser.prepare_analysis_input(dialect)
    }

    /// Use the retained editing input for the analysis.
    #[must_use]
    pub fn with_resolved_input(mut self: Box<Self>, input: ResolvedAnalysisInput) -> Box<Self> {
        self.analyser = self.analyser.with_resolved_input(input);
        self
    }

    /// Restore the parent settings for an exact source point.
    pub fn configure_for_source_point(
        &mut self,
        point: &OriginalSourcePointEntry,
        parent: &AnalysisResult,
    ) -> bool {
        self.analyser.configure_for_source_point(point, parent)
    }

    /// Keep the document's source identity and interpret nothing: all the
    /// first-paint token tier reads.
    #[must_use]
    pub fn into_source_shell(mut self: Box<Self>) -> Box<Self> {
        self.analyser = self.analyser.source_shell();
        self
    }

    /// Analyse the retained read-only input with its external call-site evidence.
    pub fn analyse_readonly_document(
        mut self: Box<Self>,
        text: &str,
        dialect: &str,
        input: &ResolvedAnalysisInput,
        external_call_sites: Option<&CallSiteEvidence>,
    ) -> Result<FreshAnalysisSeed, DocumentPathUnavailable> {
        self.path_admission
            .check_current(self.source_store.as_ref())?;
        let text = tcl_lexer::normalise_lone_cr(text);
        let registry = input.borrowed_context_registry().commands();
        let declared = tcl_compiler::analyser::utils::document_declared_surface(
            &text,
            self.path_admission.analyser_path(),
            input.unit_profile().name,
        );
        let settings = self.analyser.source_compilation_settings();
        let unit = CompilationUnit::build_with_analysis_input_and_source_settings(
            &text,
            UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(input.unit_profile()),
                external_call_sites,
                declared_commands: Some(&declared),
            },
            None,
            input,
            &settings,
        )
        .with_interprocedural(registry.facts(), Some(input.unit_profile()));
        self.analyser.set_cu_override(Arc::new(unit));
        self.analyse(&text, dialect, None)
    }

    pub fn analyse(
        mut self: Box<Self>,
        text: &str,
        dialect: &str,
        namespace: Option<&str>,
    ) -> Result<FreshAnalysisSeed, DocumentPathUnavailable> {
        self.path_admission
            .check_current(self.source_store.as_ref())?;
        let text = tcl_lexer::normalise_lone_cr(text);
        let analysis = match namespace {
            Some(namespace) => self
                .analyser
                .analyse_with_source_namespace(&text, dialect, namespace),
            None => self.analyser.analyse(&text, dialect),
        };
        self.path_admission
            .check_current(self.source_store.as_ref())?;
        Ok(self.into_seed(analysis))
    }

    /// Run cooperative analysis, returning interruption separately from path refusal.
    pub fn analyse_controlled(
        self: Box<Self>,
        text: &str,
        dialect: &str,
        control: AnalysisControl,
    ) -> Result<Result<FreshAnalysisSeed, DocumentPathUnavailable>, AnalysisInterrupted> {
        if let Err(error) = self
            .path_admission
            .check_current(self.source_store.as_ref())
        {
            return Ok(Err(error));
        }
        let text = tcl_lexer::normalise_lone_cr(text);
        let Self {
            path_admission,
            source_store,
            analyser,
            analyser_inputs_epoch,
            class_factory_generation,
            ..
        } = *self;
        let analysis = analyser.try_analyse_owned(&text, dialect, None, control)?;
        if let Err(error) = path_admission.check_current(source_store.as_ref()) {
            return Ok(Err(error));
        }
        Ok(Ok(FreshAnalysisSeed {
            path_admission,
            analysis: Arc::new(analysis),
            analyser_inputs_epoch,
            class_factory_generation,
        }))
    }

    pub fn analyse_conditional_region(
        mut self: Box<Self>,
        region: &OriginalSourceConditionalRegion,
        parent: &AnalysisResult,
        child_prefix: &AnalysisResult,
    ) -> Result<Option<FreshAnalysisSeed>, DocumentPathUnavailable> {
        self.path_admission
            .check_current(self.source_store.as_ref())?;
        let analysis = self
            .analyser
            .analyse_source_region(region, parent, child_prefix);
        self.path_admission
            .check_current(self.source_store.as_ref())?;
        Ok(analysis.map(|analysis| self.into_seed(analysis)))
    }

    pub fn analyse_source_view(
        mut self: Box<Self>,
        source: &str,
        dialect: &str,
        point: &OriginalSourcePointEntry,
    ) -> Result<Option<FreshAnalysisSeed>, DocumentPathUnavailable> {
        self.path_admission
            .check_current(self.source_store.as_ref())?;
        let source = tcl_lexer::normalise_lone_cr(source);
        let analysis = self
            .analyser
            .analyse_with_source_point_entry(&source, dialect, point);
        self.path_admission
            .check_current(self.source_store.as_ref())?;
        Ok(analysis.map(|analysis| self.into_seed(analysis)))
    }

    fn into_seed(self: Box<Self>, analysis: AnalysisResult) -> FreshAnalysisSeed {
        FreshAnalysisSeed {
            path_admission: self.path_admission,
            analysis: Arc::new(analysis),
            analyser_inputs_epoch: self.analyser_inputs_epoch,
            class_factory_generation: self.class_factory_generation,
        }
    }
}
