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

//! The session's outbound LSP operations.

use std::borrow::Cow;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use ls_types::{
    ConfigurationItem, Diagnostic, MessageActionItem, MessageType, Registration,
    ShowDocumentParams, Unregistration, Uri, WorkspaceEdit,
};
use serde_json::Value;

pub(crate) type ClientFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub(crate) type ClientResult<T> = Result<T, ClientError>;

pub(crate) enum Refresh {
    SemanticTokens,
    FoldingRanges,
    CodeLens,
    Diagnostics,
}

/// A reply error from the editor or a failure to complete the request.
pub(crate) struct ClientError {
    code: i64,
    description: &'static str,
    message: Cow<'static, str>,
    data: Option<Value>,
}

impl ClientError {
    pub(crate) const fn new(
        code: i64,
        description: &'static str,
        message: Cow<'static, str>,
        data: Option<Value>,
    ) -> Self {
        Self {
            code,
            description,
            message,
            data,
        }
    }
}

impl fmt::Debug for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientError")
            .field("code", &self.code)
            .field("message", &self.message)
            .field("data", &self.data)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.description, self.message)
    }
}

impl std::error::Error for ClientError {}

/// Outbound operations complete on the caller's task. Notifications can wait
/// for send capacity, and dropping a request future drops the local wait.
pub(crate) trait ClientSink: Send + Sync {
    fn publish_diagnostics(
        &self,
        uri: Uri,
        diagnostics: Vec<Diagnostic>,
        version: Option<i32>,
    ) -> ClientFuture<'_, ()>;

    fn log_message(&self, level: MessageType, text: String) -> ClientFuture<'_, ()>;
    fn show_message(&self, level: MessageType, text: String) -> ClientFuture<'_, ()>;

    fn spec_packs_reloaded(
        &self,
        changed: bool,
        pack_file_extensions: Vec<Value>,
    ) -> ClientFuture<'_, ()>;

    fn refresh(&self, kind: Refresh) -> ClientFuture<'_, ClientResult<()>>;
    fn configuration(
        &self,
        items: Vec<ConfigurationItem>,
    ) -> ClientFuture<'_, ClientResult<Vec<Value>>>;

    fn register_capability(&self, items: Vec<Registration>) -> ClientFuture<'_, ClientResult<()>>;
    fn unregister_capability(
        &self,
        items: Vec<Unregistration>,
    ) -> ClientFuture<'_, ClientResult<()>>;

    fn show_message_request(
        &self,
        level: MessageType,
        text: String,
        actions: Option<Vec<MessageActionItem>>,
    ) -> ClientFuture<'_, ClientResult<Option<MessageActionItem>>>;

    fn show_document(&self, params: ShowDocumentParams) -> ClientFuture<'_, ClientResult<bool>>;
    fn apply_edit(&self, edit: WorkspaceEdit) -> ClientFuture<'_, ClientResult<bool>>;
}

pub(crate) const CLIENT_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Let a handler finish even if the editor exits without sending a reply.
/// Dropping this wait leaves routing for any late reply with the transport.
pub(crate) async fn bounded_client_request<T>(
    request: impl Future<Output = ClientResult<T>>,
) -> ClientResult<T> {
    match crate::rt::timeout(CLIENT_REQUEST_TIMEOUT, request).await {
        Ok(result) => result,
        Err(_elapsed) => Err(ClientError::new(
            -32603,
            "Internal error",
            format!(
                "tcl-lsp: the editor did not answer a server-to-client request within {}s",
                CLIENT_REQUEST_TIMEOUT.as_secs()
            )
            .into(),
            None,
        )),
    }
}
