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

//! Host wiring for diagnostics delivery and completion state.

use std::collections::HashMap;
use std::sync::Arc;

use ls_types::{Diagnostic, Uri};
use tcl_lsp_diagnostics::pack_notices::PackNotices;
use tcl_lsp_diagnostics::publisher::DiagnosticMailbox;
use tokio::sync::Mutex;

use crate::current_diagnostics::DiagnosticCompletionEntry;
use tcl_lsp_session::client_sink::ClientSink;

pub(crate) use tcl_lsp_diagnostics::publisher::DiagnosticPublishOutcome;

pub(in super::super) struct DiagnosticPublisher {
    pub(in super::super) completion: Mutex<HashMap<Uri, DiagnosticCompletionEntry>>,
    mailbox: Arc<DiagnosticMailbox>,
    pub(in super::super) pack_notices: PackNotices,
}

impl DiagnosticPublisher {
    pub(in super::super) fn new(client: Arc<dyn ClientSink>) -> Self {
        Self {
            completion: Mutex::new(HashMap::new()),
            mailbox: Arc::new(DiagnosticMailbox::new(client)),
            pack_notices: PackNotices::default(),
        }
    }

    /// Commit one publication and return an acknowledgement for its eventual
    /// delivery. A superseded pending item is explicitly settled as such, so
    /// its caller cannot emit a completion marker for a state never delivered.
    pub(in super::super) fn enqueue(
        &self,
        uri: Uri,
        diagnostics: Vec<Diagnostic>,
        version: Option<i32>,
        client_supports_pull: bool,
        announce: bool,
    ) -> tokio::sync::oneshot::Receiver<DiagnosticPublishOutcome> {
        self.enqueue_assembled(uri, diagnostics, version, client_supports_pull, announce)
    }

    /// [`Self::enqueue`] for a set the caller has already assembled — the pull
    /// path, which has to cache the same bytes it publishes and so merges the
    /// pack notices in itself.
    pub(in super::super) fn enqueue_assembled(
        &self,
        uri: Uri,
        diagnostics: Vec<Diagnostic>,
        version: Option<i32>,
        client_supports_pull: bool,
        announce: bool,
    ) -> tokio::sync::oneshot::Receiver<DiagnosticPublishOutcome> {
        self.mailbox
            .enqueue(uri, diagnostics, version, client_supports_pull, announce)
    }
}
