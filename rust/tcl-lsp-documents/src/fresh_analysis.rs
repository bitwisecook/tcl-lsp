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

use std::sync::Arc;

use ls_types::Uri;
use tcl_binding::command_binding::{OriginalSourceConditionalRegion, OriginalSourcePointEntry};
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
use tcl_compiler::unit_scope::CallSiteEvidence;
use tcl_lsp_session::fresh_analysis_cache::FreshAnalyserInputs;
use tcl_model::analysis_control::{AnalysisControl, AnalysisInterrupted};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::OverlayMiss;
use tcl_source_store::SourceStore;

use crate::path_admission::{DocumentPathAdmission, DocumentPathUnavailable};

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
