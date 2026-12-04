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

//! Open documents: their state, the map that holds them, the order edits apply in and the reads requests take.

use tcl_lsp_documents::fresh_analysis::FreshAnalysisError;
use tcl_lsp_documents::path_admission::DocumentPathLookupError;
use tcl_lsp_session::serve_error::{ServeError, ServeErrorCode};

use crate::{Arc, DocumentState, Uri, core_rename_safety, jsonrpc};

mod edit_order;
mod path_admission;
mod per_uri_caches;
mod reads;
mod requests;
mod stall_report;
mod state;
mod unpark_watchdog;

pub(super) use edit_order::EDIT_BARRIER_STALL_WARN;
#[cfg(test)]
pub(super) use stall_report::{
    DOCUMENTS_CONTENTION_SAMPLE_GAP, describe_documents_contention, describe_documents_waiters,
};
pub(super) use tcl_lsp_documents::document_state::{DocumentPublication, DocumentReadiness};
pub use tcl_lsp_documents::path_admission::canonical_file_uri;
pub(super) use tcl_lsp_documents::path_admission::{
    DocumentPathAdmission, DocumentPathUnavailable, constructed_file_uri,
};
#[cfg(not(target_family = "wasm"))]
#[cfg(test)]
pub(super) use unpark_watchdog::{
    NUDGE_WAITER_THRESHOLD, NudgeTarget, nudge_reason, unpark_watchdog_step,
};
#[cfg(not(target_family = "wasm"))]
pub use unpark_watchdog::{UNPARK_NUDGES, spawn_unpark_watchdog};

pub(super) type DocumentStore = tcl_lsp_session::document_store::DocumentStore<DocumentState>;
pub(super) type DocumentsGuard<'a> =
    tcl_lsp_session::document_store::DocumentsGuard<'a, DocumentState>;

#[derive(Debug, Clone)]
pub(super) enum DocumentSourceUnavailable {
    ConditionalAdvice {
        uri: Uri,
    },
    Admission(DocumentPathUnavailable),
    Worker {
        uri: Uri,
    },
    Read {
        uri: Uri,
        cause: Arc<std::io::Error>,
    },
    ConfigurationWorker {
        cause: String,
    },
    ScanWorker {
        cause: String,
    },
    PublishedPathUnavailable {
        uri: Uri,
    },
    InvalidStoredUri {
        original: String,
    },
}

/// Saved document bytes paired with the admission used to read them.
pub(super) type SavedSourceBytes = Vec<(Arc<DocumentPathAdmission>, Arc<[u8]>)>;

pub(super) type DocumentSourceResult<T> = Result<T, DocumentSourceUnavailable>;

impl std::fmt::Display for DocumentSourceUnavailable {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ConditionalAdvice { uri } => write!(
                out,
                "conditional source advice for {} is unavailable",
                uri.as_str()
            ),
            Self::Admission(error) => std::fmt::Display::fmt(error, out),
            Self::ConfigurationWorker { cause } => {
                write!(out, "configuration reload worker is unavailable: {cause}")
            }
            Self::ScanWorker { cause } => write!(out, "source scan worker is unavailable: {cause}"),
            Self::PublishedPathUnavailable { uri } => write!(
                out,
                "published source path is unavailable for {}",
                uri.as_str()
            ),
            Self::InvalidStoredUri { original } => {
                write!(out, "stored source URI is invalid: {original}")
            }
            Self::Read { uri, cause } => write!(
                out,
                "source read for {} is unavailable: {cause}",
                uri.as_str()
            ),
            Self::Worker { uri } => write!(
                out,
                "source analysis worker for {} is unavailable",
                uri.as_str()
            ),
        }
    }
}

impl std::error::Error for DocumentSourceUnavailable {}

impl From<DocumentPathUnavailable> for DocumentSourceUnavailable {
    fn from(error: DocumentPathUnavailable) -> Self {
        Self::Admission(error)
    }
}

impl From<DocumentPathLookupError> for DocumentSourceUnavailable {
    fn from(error: DocumentPathLookupError) -> Self {
        match error {
            DocumentPathLookupError::Admission(error) => Self::Admission(error),
            DocumentPathLookupError::PublishedPathUnavailable { uri } => {
                Self::PublishedPathUnavailable { uri }
            }
        }
    }
}

impl From<FreshAnalysisError> for DocumentSourceUnavailable {
    fn from(error: FreshAnalysisError) -> Self {
        match error {
            FreshAnalysisError::Path(error) => error.into(),
            FreshAnalysisError::Worker { uri } => Self::Worker { uri },
        }
    }
}

impl From<DocumentSourceUnavailable> for ServeError {
    fn from(error: DocumentSourceUnavailable) -> Self {
        Self {
            code: if matches!(
                error,
                DocumentSourceUnavailable::Worker { .. }
                    | DocumentSourceUnavailable::ConfigurationWorker { .. }
                    | DocumentSourceUnavailable::ScanWorker { .. }
            ) {
                ServeErrorCode::InternalError
            } else {
                ServeErrorCode::InvalidParams
            },
            message: error.to_string().into(),
            data: None,
        }
    }
}

impl From<DocumentSourceUnavailable> for jsonrpc::Error {
    fn from(error: DocumentSourceUnavailable) -> Self {
        crate::service::error::encode(error.into())
    }
}

impl From<DocumentSourceUnavailable> for core_rename_safety::RenameRefusal {
    fn from(error: DocumentSourceUnavailable) -> Self {
        Self {
            reason: error.to_string(),
            range: None,
        }
    }
}
