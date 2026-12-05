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
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};

use ls_types::{
    Diagnostic, DocumentDiagnosticParams, DocumentDiagnosticReport, DocumentDiagnosticReportResult,
    FullDocumentDiagnosticReport, RelatedFullDocumentDiagnosticReport,
    RelatedUnchangedDocumentDiagnosticReport, UnchangedDocumentDiagnosticReport, Uri,
    WorkspaceDiagnosticParams, WorkspaceDiagnosticReport, WorkspaceDiagnosticReportResult,
    WorkspaceDocumentDiagnosticReport, WorkspaceFullDocumentDiagnosticReport,
    WorkspaceUnchangedDocumentDiagnosticReport,
};

use tcl_lsp_session::serve_error::{ServeError, ServeErrorCode};

use crate::DiagnosticUnavailable;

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
fn document_report(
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
fn workspace_report(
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

/// A direct report requires either a writer to finish or new producer inputs.
#[derive(Debug)]
pub enum DirectDiagnosticProductionFailure {
    /// A pending write cancelled the current report production.
    PendingWrite,
    /// Production refused or failed with this reason.
    Unavailable(DiagnosticUnavailable),
}

impl From<DiagnosticUnavailable> for DirectDiagnosticProductionFailure {
    fn from(reason: DiagnosticUnavailable) -> Self {
        Self::Unavailable(reason)
    }
}

impl DirectDiagnosticProductionFailure {
    fn reason(self) -> DiagnosticUnavailable {
        match self {
            Self::PendingWrite => DiagnosticUnavailable::Cancelled,
            Self::Unavailable(reason) => reason,
        }
    }
}

/// Source and publication services used by the pull diagnostic requests.
pub trait PullDiagnosticHost: Sync {
    /// Reports computed from a host-owned source receipt, awaiting admission.
    type ProducedReport: Send;
    /// Errors already produced by the host's source or publication services.
    type RequestError: Send;

    /// Encode a pull handler's error at the request boundary.
    fn encode_error(error: ServeError) -> Self::RequestError;

    /// The current set of URIs participating in pull diagnostic publication.
    fn participant_uris(&self) -> impl Future<Output = Vec<Uri>> + Send;

    /// Reborrow the jointly current, already published reports for these URIs.
    fn current_reports(
        &self,
        uris: &[Uri],
    ) -> impl Future<
        Output = Result<
            Result<Vec<PullDiagnosticReport>, DiagnosticUnavailable>,
            Self::RequestError,
        >,
    > + Send;

    /// Compute a report with its own current source and provider receipt.
    fn produce_report(
        &self,
        uri: &Uri,
    ) -> impl Future<Output = Result<Self::ProducedReport, DirectDiagnosticProductionFailure>> + Send;

    /// Admit the report against its source and publish it on the pull path.
    fn publish_report(
        &self,
        uri: &Uri,
        produced: Self::ProducedReport,
    ) -> impl Future<
        Output = Result<Result<PullDiagnosticReport, DiagnosticUnavailable>, Self::RequestError>,
    > + Send;
}

/// Serve a pull for one current document.
pub async fn serve_document_diagnostic<H: PullDiagnosticHost>(
    host: &H,
    params: DocumentDiagnosticParams,
) -> Result<DocumentDiagnosticReportResult, H::RequestError> {
    let report = ensure_current_report(host, &params.text_document.uri).await?;
    Ok(document_report(
        report,
        params.previous_result_id.as_deref(),
    ))
}

/// Serve a workspace pull over jointly current source-owned reports.
pub async fn serve_workspace_diagnostic<H: PullDiagnosticHost>(
    host: &H,
    params: WorkspaceDiagnosticParams,
) -> Result<WorkspaceDiagnosticReportResult, H::RequestError> {
    // The participant set identifies requested URIs, not completion. Each
    // payload must reborrow its own acknowledged original publisher.
    let uris = host.participant_uris().await;
    for uri in &uris {
        ensure_current_report(host, uri).await?;
    }
    let reports = host
        .current_reports(&uris)
        .await?
        .map_err(report_unavailable::<H>)?;
    Ok(workspace_report(params, reports))
}

async fn ensure_current_report<H: PullDiagnosticHost>(
    host: &H,
    uri: &Uri,
) -> Result<PullDiagnosticReport, H::RequestError> {
    // One pending-write recovery across both publication attempts. A stale
    // admission gets one new production without reusing the old receipt.
    let mut pending_write_retry_available = true;
    let mut stale_retry_available = true;
    loop {
        if let Some(report) = current_report(host, uri).await? {
            return Ok(report);
        }
        let produced = host.produce_report(uri).await;
        let produced = if matches!(
            &produced,
            Err(DirectDiagnosticProductionFailure::PendingWrite)
        ) && pending_write_retry_available
        {
            pending_write_retry_available = false;
            if let Some(report) = current_report(host, uri).await? {
                return Ok(report);
            }
            host.produce_report(uri).await
        } else {
            produced
        }
        .map_err(|failure| report_unavailable::<H>(failure.reason()))?;
        match host.publish_report(uri, produced).await? {
            Ok(report) => return Ok(report),
            Err(DiagnosticUnavailable::Stale) if std::mem::take(&mut stale_retry_available) => {}
            Err(reason) => return Err(report_unavailable::<H>(reason)),
        }
    }
}

async fn current_report<H: PullDiagnosticHost>(
    host: &H,
    uri: &Uri,
) -> Result<Option<PullDiagnosticReport>, H::RequestError> {
    match host.current_reports(std::slice::from_ref(uri)).await? {
        Ok(reports) => {
            debug_assert_eq!(reports.len(), 1);
            reports
                .into_iter()
                .next()
                .map(Some)
                .ok_or_else(|| report_unavailable::<H>(DiagnosticUnavailable::Context))
        }
        Err(_) => Ok(None),
    }
}

fn report_unavailable<H: PullDiagnosticHost>(reason: DiagnosticUnavailable) -> H::RequestError {
    H::encode_error(ServeError {
        code: ServeErrorCode::ContentModified,
        message: "Current diagnostic report is unavailable".into(),
        data: Some(serde_json::json!({ "reason": reason })),
    })
}
