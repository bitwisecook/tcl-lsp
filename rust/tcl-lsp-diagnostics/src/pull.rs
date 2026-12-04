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

//! Wire reports shared by direct and acknowledged diagnostic publication.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use ls_types::{
    Diagnostic, DocumentDiagnosticReport, DocumentDiagnosticReportResult,
    FullDocumentDiagnosticReport, RelatedFullDocumentDiagnosticReport,
    RelatedUnchangedDocumentDiagnosticReport, UnchangedDocumentDiagnosticReport, Uri,
    WorkspaceDiagnosticParams, WorkspaceDiagnosticReport, WorkspaceDiagnosticReportResult,
    WorkspaceDocumentDiagnosticReport, WorkspaceFullDocumentDiagnosticReport,
    WorkspaceUnchangedDocumentDiagnosticReport,
};

/// The wire fields of a diagnostic report checked against the retained source.
pub struct PullDiagnosticReport {
    /// The source URI for the report.
    pub uri: Uri,
    /// The version of the source used to produce the report.
    pub version: Option<i32>,
    /// The identifier issued for this diagnostic set.
    pub result_id: String,
    /// The diagnostics produced from that source.
    pub diagnostics: Vec<Diagnostic>,
}

/// Issue the identifier used by both push and pull diagnostic producers.
#[must_use]
pub fn next_pull_diag_result_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("pd-{id}")
}

/// Compare the requested previous result with the current document report.
#[must_use]
pub fn document_report(
    report: PullDiagnosticReport,
    previous_result_id: Option<&str>,
) -> DocumentDiagnosticReportResult {
    let report = if previous_result_id == Some(report.result_id.as_str()) {
        DocumentDiagnosticReport::Unchanged(RelatedUnchangedDocumentDiagnosticReport {
            related_documents: None,
            unchanged_document_diagnostic_report: UnchangedDocumentDiagnosticReport {
                result_id: report.result_id,
            },
        })
    } else {
        DocumentDiagnosticReport::Full(RelatedFullDocumentDiagnosticReport {
            related_documents: None,
            full_document_diagnostic_report: FullDocumentDiagnosticReport {
                result_id: Some(report.result_id),
                items: report.diagnostics,
            },
        })
    };
    DocumentDiagnosticReportResult::Report(report)
}

/// Compare each current workspace report with the client's result ID for its URI.
#[must_use]
pub fn workspace_report(
    params: WorkspaceDiagnosticParams,
    reports: impl IntoIterator<Item = PullDiagnosticReport>,
) -> WorkspaceDiagnosticReportResult {
    let previous: HashMap<Uri, String> = params
        .previous_result_ids
        .into_iter()
        .map(|entry| (entry.uri, entry.value))
        .collect();
    let items = reports
        .into_iter()
        .map(|report| {
            let uri = report.uri;
            let version = report.version.map(i64::from);
            if previous.get(&uri).map(String::as_str) == Some(report.result_id.as_str()) {
                WorkspaceDocumentDiagnosticReport::Unchanged(
                    WorkspaceUnchangedDocumentDiagnosticReport {
                        uri,
                        version,
                        unchanged_document_diagnostic_report: UnchangedDocumentDiagnosticReport {
                            result_id: report.result_id,
                        },
                    },
                )
            } else {
                WorkspaceDocumentDiagnosticReport::Full(WorkspaceFullDocumentDiagnosticReport {
                    uri,
                    version,
                    full_document_diagnostic_report: FullDocumentDiagnosticReport {
                        result_id: Some(report.result_id),
                        items: report.diagnostics,
                    },
                })
            }
        })
        .collect();
    WorkspaceDiagnosticReportResult::Report(WorkspaceDiagnosticReport { items })
}
