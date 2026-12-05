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

use ls_types::{
    ConfigurationItem, Diagnostic, MessageActionItem, MessageType, Registration,
    ShowDocumentParams, Unregistration, Uri, WorkspaceEdit,
};
use serde_json::Value;
use tower_lsp_server::{Client, jsonrpc};

use tcl_lsp_session::client_sink::{ClientError, ClientFuture, ClientResult, ClientSink, Refresh};

/// LSP 3.18's folding refresh is missing from ls-types 0.0.6.
enum FoldingRangeRefreshRequest {}

impl ls_types::request::Request for FoldingRangeRefreshRequest {
    type Params = ();
    type Result = ();
    const METHOD: &'static str = "workspace/foldingRange/refresh";
}

struct SpecPacksReloaded;

impl ls_types::notification::Notification for SpecPacksReloaded {
    type Params = Value;
    const METHOD: &'static str = "tcl-lsp/specPacksReloaded";
}

fn client_error(error: jsonrpc::Error) -> ClientError {
    ClientError::new(
        error.code.code(),
        error.code.description(),
        error.message,
        error.data,
    )
}

/// Adapt Tower's client socket to the session's outbound interface.
pub(crate) struct TowerClientSink(pub(crate) Client);

impl ClientSink for TowerClientSink {
    fn publish_diagnostics(
        &self,
        uri: Uri,
        diagnostics: Vec<Diagnostic>,
        version: Option<i32>,
    ) -> ClientFuture<'_, ()> {
        Box::pin(Client::publish_diagnostics(
            &self.0,
            uri,
            diagnostics,
            version,
        ))
    }

    fn log_message(&self, level: MessageType, text: String) -> ClientFuture<'_, ()> {
        Box::pin(Client::log_message(&self.0, level, text))
    }

    fn show_message(&self, level: MessageType, text: String) -> ClientFuture<'_, ()> {
        Box::pin(Client::show_message(&self.0, level, text))
    }

    fn spec_packs_reloaded(
        &self,
        changed: bool,
        pack_file_extensions: Vec<Value>,
    ) -> ClientFuture<'_, ()> {
        Box::pin(async move {
            self.0
                .send_notification::<SpecPacksReloaded>(serde_json::json!({
                    "changed": changed,
                    "pack_file_extensions": pack_file_extensions,
                }))
                .await;
        })
    }

    fn refresh(&self, kind: Refresh) -> ClientFuture<'_, ClientResult<()>> {
        Box::pin(async move {
            let reply = match kind {
                Refresh::SemanticTokens => self.0.semantic_tokens_refresh().await,
                Refresh::FoldingRanges => {
                    self.0.send_request::<FoldingRangeRefreshRequest>(()).await
                }
                Refresh::CodeLens => self.0.code_lens_refresh().await,
                Refresh::Diagnostics => self.0.workspace_diagnostic_refresh().await,
            };
            reply.map_err(client_error)
        })
    }

    fn configuration(
        &self,
        items: Vec<ConfigurationItem>,
    ) -> ClientFuture<'_, ClientResult<Vec<Value>>> {
        Box::pin(async move {
            Client::configuration(&self.0, items)
                .await
                .map_err(client_error)
        })
    }

    fn register_capability(&self, items: Vec<Registration>) -> ClientFuture<'_, ClientResult<()>> {
        Box::pin(async move {
            Client::register_capability(&self.0, items)
                .await
                .map_err(client_error)
        })
    }

    fn unregister_capability(
        &self,
        items: Vec<Unregistration>,
    ) -> ClientFuture<'_, ClientResult<()>> {
        Box::pin(async move {
            Client::unregister_capability(&self.0, items)
                .await
                .map_err(client_error)
        })
    }

    fn show_message_request(
        &self,
        level: MessageType,
        text: String,
        actions: Option<Vec<MessageActionItem>>,
    ) -> ClientFuture<'_, ClientResult<Option<MessageActionItem>>> {
        Box::pin(async move {
            Client::show_message_request(&self.0, level, text, actions)
                .await
                .map_err(client_error)
        })
    }

    fn show_document(&self, params: ShowDocumentParams) -> ClientFuture<'_, ClientResult<bool>> {
        Box::pin(async move {
            Client::show_document(&self.0, params)
                .await
                .map_err(client_error)
        })
    }

    fn apply_edit(&self, edit: WorkspaceEdit) -> ClientFuture<'_, ClientResult<bool>> {
        Box::pin(async move {
            Client::apply_edit(&self.0, edit)
                .await
                .map(|reply| reply.applied)
                .map_err(client_error)
        })
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use std::future::{Future, ready};
    use std::time::Duration;

    use futures_util::{SinkExt as _, StreamExt as _};
    use ls_types::{InitializeParams, InitializeResult};
    use serde_json::{Value, json};
    use tower::{Service as _, ServiceExt as _};
    use tower_lsp_server::jsonrpc::{self, Error, ErrorCode, Request, Response};
    use tower_lsp_server::{LanguageServer, LspService};

    use tcl_lsp_session::client_sink::{ClientSink, bounded_client_request};

    struct Server;

    impl LanguageServer for Server {
        fn initialize(
            &self,
            _: InitializeParams,
        ) -> impl Future<Output = jsonrpc::Result<InitializeResult>> {
            ready(Ok(InitializeResult::default()))
        }

        fn shutdown(&self) -> impl Future<Output = jsonrpc::Result<()>> {
            ready(Ok(()))
        }
    }

    #[tokio::test(start_paused = true)]
    async fn timed_out_registration_leaves_the_socket_ready_for_the_next_request() {
        let mut client = None;
        let (mut service, socket) = LspService::new(|transport| {
            client = Some(super::TowerClientSink(transport));
            Server
        });
        let sink: &dyn ClientSink = client.as_ref().unwrap();
        let response = service
            .ready()
            .await
            .unwrap()
            .call(
                Request::build("initialize")
                    .id(0)
                    .params(json!({ "capabilities": {} }))
                    .finish(),
            )
            .await
            .unwrap()
            .unwrap();
        assert!(response.is_ok());

        let (mut requests, mut responses) = socket.split();
        let registration_id = |request: Request| {
            assert_eq!(request.method(), "client/registerCapability");
            assert_eq!(request.params(), Some(&json!({ "registrations": [] })));
            let (_, id, _) = request.into_parts();
            id.expect("registration must carry a request ID")
        };
        let (expired, timed_out_id) = tokio::join!(
            bounded_client_request(sink.register_capability(Vec::new())),
            async {
                let request = tokio::time::timeout(Duration::from_secs(1), requests.next())
                    .await
                    .expect("registration must be sent before its reply deadline")
                    .unwrap();
                registration_id(request)
            },
        );
        assert_eq!(
            expired.unwrap_err().to_string(),
            "Internal error: tcl-lsp: the editor did not answer a server-to-client request within 10s",
        );

        let (next, ()) = tokio::join!(
            bounded_client_request(sink.register_capability(Vec::new())),
            async {
                let request = tokio::time::timeout(Duration::from_secs(1), requests.next())
                    .await
                    .expect("registration after timeout must be sent")
                    .unwrap();
                let next_id = registration_id(request);
                assert_ne!(next_id, timed_out_id);
                responses
                    .send(Response::from_parts(timed_out_id, Ok(Value::Null)))
                    .await
                    .unwrap();
                responses
                    .send(Response::from_parts(
                        next_id,
                        Err(Error {
                            code: ErrorCode::ServerError(-32091),
                            message: "editor declined registration".into(),
                            data: Some(json!({ "reason": "unsupported" })),
                        }),
                    ))
                    .await
                    .unwrap();
            },
        );
        assert_eq!(
            next.unwrap_err().to_string(),
            "Server error: editor declined registration",
        );
    }
}
