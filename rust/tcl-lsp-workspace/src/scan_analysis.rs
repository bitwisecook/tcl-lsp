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

//! Analysis and coverage classification for the bounded workspace scan.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use ls_types::Uri;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lsp_documents::fresh_analysis::{FreshAnalysisDriver, FreshAnalysisSeed};
use tcl_lsp_documents::path_admission::{DocumentPathUnavailable, source_read_is_absent};
use tcl_lsp_documents::provider_source::ClosedProviderDialect;
use tcl_lsp_session::rt::{self, JoinError};
use tcl_source_store::SourceStore;
use tokio::sync::OwnedSemaphorePermit;

use crate::{WorkspaceScanTaskWindow, workspace_scan_trace};

/// A closed document and its receipts for host publication.
pub struct ScannedDocument {
    pub uri: Uri,
    pub text: String,
    pub dialect: String,
    pub expected_analyser_inputs_epoch: Option<u64>,
    pub expected_class_factory_generation: Option<u64>,
    pub seed: FreshAnalysisSeed,
}

impl ScannedDocument {
    /// Convert the admitted scan result into the row used by source publication.
    #[must_use]
    pub fn into_index_row(self) -> (Uri, String, String, AnalysisResult) {
        let analysis = match self.seed.analysis.analysis_context_unavailable.as_ref() {
            Some(miss) => {
                let mut result = AnalysisResult::default();
                result.dialect.clone_from(&self.dialect);
                result.analysis_context_unavailable = Some(miss.clone());
                result
            }
            None => Arc::try_unwrap(self.seed.analysis).unwrap_or_else(|shared| (*shared).clone()),
        };
        (self.uri, self.text, self.dialect, analysis)
    }
}

/// The admitted candidate and the scan inputs captured by the host.
pub struct WorkspaceScanWorker {
    pub open: Arc<HashSet<Uri>>,
    pub uri: Uri,
    pub driver: Box<FreshAnalysisDriver>,
    pub store: Arc<dyn SourceStore>,
    pub path: PathBuf,
    pub scan_analyser_inputs_epoch: u64,
    pub scan_class_factory_generation: u64,
    pub document_dialect_overrides: Arc<HashMap<String, String>>,
    pub folder_dialects: Arc<Vec<(Uri, String)>>,
    pub default_dialect: String,
}

/// The outcome of considering one path for the workspace index.
pub enum WorkspaceScanCandidate {
    Open,
    Absent,
    Available(Box<ScannedDocument>),
    Unavailable(WorkspaceScanUnavailable),
}

/// Why a candidate could not contribute to complete scan coverage.
#[derive(Debug)]
pub enum WorkspaceScanUnavailable {
    Admission(DocumentPathUnavailable),
    Read { uri: Uri, cause: std::io::Error },
    InputsChanged,
    Worker(JoinError),
}

impl WorkspaceScanTaskWindow<WorkspaceScanCandidate> {
    /// Read and analyse a candidate while holding its permit through the worker join.
    pub fn enqueue_workspace_scan_candidate(
        &mut self,
        permit: OwnedSemaphorePermit,
        worker: WorkspaceScanWorker,
        resolve_dialect: ClosedProviderDialect,
    ) {
        self.spawn(async move {
            let _permit = permit;
            rt::spawn_blocking(move || {
                worker
                    .analyse(resolve_dialect)
                    .unwrap_or_else(WorkspaceScanCandidate::Unavailable)
            })
            .await
            .unwrap_or_else(WorkspaceScanCandidate::unavailable_scan_worker)
        });
    }
}

impl WorkspaceScanWorker {
    fn analyse(
        self,
        resolve_dialect: ClosedProviderDialect,
    ) -> Result<WorkspaceScanCandidate, WorkspaceScanUnavailable> {
        let Self {
            open,
            uri,
            driver,
            store,
            path,
            scan_analyser_inputs_epoch,
            scan_class_factory_generation,
            document_dialect_overrides,
            folder_dialects,
            default_dialect,
        } = self;
        if open.contains(&uri) {
            return Ok(WorkspaceScanCandidate::Open);
        }
        driver
            .path_admission()
            .check_for(&uri, store.as_ref())
            .map_err(WorkspaceScanUnavailable::Admission)?;

        // Read the discovered path with the shared decoder so ill-formed bytes
        // do not silently remove a file from the index.
        let (raw, _) = match store.read_source_as(&path, driver.analyser().script_encoding) {
            Ok(source) => source,
            Err(cause) if source_read_is_absent(store.as_ref(), &path, &cause) => {
                driver
                    .path_admission()
                    .check_for(&uri, store.as_ref())
                    .map_err(WorkspaceScanUnavailable::Admission)?;
                return Ok(WorkspaceScanCandidate::Absent);
            }
            Err(cause) => return Err(WorkspaceScanUnavailable::Read { uri, cause }),
        };
        let text = tcl_lexer::normalise_lone_cr(&raw).into_owned();
        if driver.analyser_inputs_epoch() != scan_analyser_inputs_epoch
            || driver.class_factory_generation() != scan_class_factory_generation
        {
            return Err(WorkspaceScanUnavailable::InputsChanged);
        }
        let dialect = resolve_dialect(
            &uri,
            &text,
            document_dialect_overrides
                .get(uri.as_str())
                .map(String::as_str),
            &folder_dialects,
            &default_dialect,
        );
        workspace_scan_trace!(
            "candidate.analysis.begin path={path:?} bytes={} dialect={dialect}",
            text.len()
        );
        let seed = driver
            .analyse(&text, &dialect, None)
            .map_err(WorkspaceScanUnavailable::Admission)?;
        // A merge batch holds many finished analyses at once; only the index
        // reads them, and none of its answers depends on a warm query memo.
        if let Some(realm) =
            tcl_binding::command_binding::body_report::BodyReport::retained_command_realm(
                seed.analysis.as_ref(),
            )
        {
            realm.release_query_memos();
        }
        workspace_scan_trace!(
            "candidate.analysis.end path={path:?} commands={} procedures={} classes={}",
            seed.analysis.command_invocations.len(),
            seed.analysis.all_procs.len(),
            seed.analysis.all_classes.len()
        );
        Ok(WorkspaceScanCandidate::Available(Box::new(
            ScannedDocument {
                uri,
                text,
                dialect,
                expected_analyser_inputs_epoch: Some(scan_analyser_inputs_epoch),
                expected_class_factory_generation: Some(scan_class_factory_generation),
                seed,
            },
        )))
    }
}

impl WorkspaceScanCandidate {
    /// Append a publishable row and report whether the batch grew.
    /// Worker failures and unavailable declaration walks leave coverage incomplete.
    pub fn append_workspace_scan_candidate(
        result: Result<Self, JoinError>,
        batch: &mut Vec<ScannedDocument>,
        coverage_complete: &mut bool,
    ) -> bool {
        match result.unwrap_or_else(Self::unavailable_scan_worker) {
            Self::Open | Self::Absent => false,
            Self::Unavailable(_) => {
                *coverage_complete = false;
                false
            }
            Self::Available(item) => {
                *coverage_complete &= item.seed.analysis.analysis_context_unavailable.is_none();
                batch.push(*item);
                true
            }
        }
    }

    fn unavailable_scan_worker(error: JoinError) -> Self {
        Self::Unavailable(WorkspaceScanUnavailable::Worker(error))
    }
}
