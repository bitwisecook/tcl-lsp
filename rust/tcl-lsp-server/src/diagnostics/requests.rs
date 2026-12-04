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

//! The pull-diagnostics request handlers.

use tcl_lsp_diagnostics::pull;

use crate::{
    Backend, DocumentDiagnosticParams, DocumentDiagnosticReportResult, WorkspaceDiagnosticParams,
    WorkspaceDiagnosticReportResult, jsonrpc,
};

impl Backend {
    pub(crate) async fn serve_diagnostic(
        &self,
        params: DocumentDiagnosticParams,
    ) -> jsonrpc::Result<DocumentDiagnosticReportResult> {
        let report = self
            .ensure_current_diagnostic_report(&params.text_document.uri)
            .await?;
        Ok(pull::document_report(
            report.wire,
            params.previous_result_id.as_deref(),
        ))
    }

    pub(crate) async fn serve_workspace_diagnostic(
        &self,
        params: WorkspaceDiagnosticParams,
    ) -> jsonrpc::Result<WorkspaceDiagnosticReportResult> {
        // The cache key set identifies requested participants, not completion.
        // Each payload must reborrow its own acknowledged original publisher.
        let uris = self
            .pull_diag_cache
            .lock()
            .await
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for uri in &uris {
            self.ensure_current_diagnostic_report(uri).await?;
        }
        let reports = self
            .current_cached_diagnostic_reports(&uris)
            .await?
            .map_err(Self::diagnostic_report_unavailable)?;
        // No await separates the jointly current source/input snapshot from
        // wire projection. Versions belong to those actual original reports.
        Ok(pull::workspace_report(
            params,
            reports.into_iter().map(|report| report.wire),
        ))
    }
}
