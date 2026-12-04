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

//! Transport wiring for pull-diagnostic requests.

use ls_types::{
    DocumentDiagnosticParams, DocumentDiagnosticReportResult, Uri, WorkspaceDiagnosticParams,
    WorkspaceDiagnosticReportResult,
};
use tcl_lsp_diagnostics::DiagnosticUnavailable;
use tcl_lsp_diagnostics::pull::{
    self, DirectDiagnosticProductionFailure, PullDiagnosticHost, PullDiagnosticReport,
};
use tcl_lsp_session::serve_error::ServeError;

use crate::current_diagnostics::ProducedDirectDiagnosticReport;
use crate::{Backend, jsonrpc};

struct BackendPullHost<'a>(&'a Backend);

impl PullDiagnosticHost for BackendPullHost<'_> {
    type ProducedReport = ProducedDirectDiagnosticReport;
    type RequestError = jsonrpc::Error;

    fn encode_error(error: ServeError) -> Self::RequestError {
        crate::service::error::encode(error)
    }

    async fn participant_uris(&self) -> Vec<Uri> {
        self.0
            .pull_diag_cache
            .lock()
            .await
            .keys()
            .cloned()
            .collect()
    }

    async fn current_reports(
        &self,
        uris: &[Uri],
    ) -> jsonrpc::Result<Result<Vec<PullDiagnosticReport>, DiagnosticUnavailable>> {
        self.0
            .current_cached_diagnostic_reports(uris)
            .await
            .map(|result| {
                result.map(|reports| reports.into_iter().map(|report| report.wire).collect())
            })
    }

    async fn produce_report(
        &self,
        uri: &Uri,
    ) -> Result<Self::ProducedReport, DirectDiagnosticProductionFailure> {
        self.0.produce_direct_diagnostic_report(uri).await
    }

    async fn publish_report(
        &self,
        uri: &Uri,
        report: Self::ProducedReport,
    ) -> jsonrpc::Result<Result<PullDiagnosticReport, DiagnosticUnavailable>> {
        self.0
            .publish_direct_diagnostic_report(uri, report)
            .await
            .map(|result| result.map(|report| report.wire))
    }
}

impl Backend {
    pub(crate) async fn serve_diagnostic(
        &self,
        params: DocumentDiagnosticParams,
    ) -> jsonrpc::Result<DocumentDiagnosticReportResult> {
        pull::serve_document_diagnostic(&BackendPullHost(self), params).await
    }

    pub(crate) async fn serve_workspace_diagnostic(
        &self,
        params: WorkspaceDiagnosticParams,
    ) -> jsonrpc::Result<WorkspaceDiagnosticReportResult> {
        pull::serve_workspace_diagnostic(&BackendPullHost(self), params).await
    }
}
