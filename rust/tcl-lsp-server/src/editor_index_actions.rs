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

use std::collections::HashMap;
use std::fs::{DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use tower_lsp_server::jsonrpc;
use tower_lsp_server::ls_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, CodeActionParams, CodeActionTriggerKind,
    Command, InitializeParams, MessageActionItem, MessageType, ShowDocumentParams,
};

use crate::{
    Backend, bounded_client_request, canonical_file_uri, client_supports_show_document,
    code_action_kind_matches,
};

const KIND: &str = "source.tcl.index";
const CLEAR: &str = "Clear Saved Indexes";
const CONFIRMATION_TIMEOUT: Duration = Duration::from_mins(2);

/// Presentation for clients that run LSP commands without rendering their response.
#[derive(Default)]
pub(super) struct EditorIndexActions {
    include_in_menu: AtomicBool,
    show_document: AtomicBool,
    shutting_down: tokio::sync::watch::Sender<bool>,
    documents: tokio::sync::Mutex<Vec<EditorDocument>>,
}

impl EditorIndexActions {
    pub(super) fn initialize(&self, params: &InitializeParams) {
        self.include_in_menu.store(
            params
                .initialization_options
                .as_ref()
                .is_some_and(|options| options["indexCodeActions"] == true),
            Ordering::Relaxed,
        );
        self.show_document
            .store(client_supports_show_document(params), Ordering::Relaxed);
    }

    pub(super) fn actions(&self, params: &CodeActionParams) -> Vec<CodeActionOrCommand> {
        if params.context.trigger_kind == Some(CodeActionTriggerKind::AUTOMATIC) {
            return Vec::new();
        }
        let include_in_menu = self.include_in_menu.load(Ordering::Relaxed);
        let requested = params
            .context
            .only
            .as_ref()
            .map_or(include_in_menu, |kinds| {
                kinds.iter().any(|kind| {
                    let kind = kind.as_str();
                    code_action_kind_matches(KIND, kind) && (include_in_menu || kind != "source")
                })
            });
        if !requested {
            return Vec::new();
        }
        [
            (CLEAR, "tcl-lsp.dropIndexes", json!({"confirm": true})),
            (
                "Rebuild Workspace Index",
                "tcl-lsp.rebuildWorkspaceIndex",
                json!({"notify": true}),
            ),
            (
                "Show Tcl Index Status",
                "tcl-lsp.indexStatus",
                json!({"open": true}),
            ),
            (
                "Generate Tcl Issue Report",
                crate::issue_report::COMMAND,
                json!({
                    "open": true,
                    "uri": params.text_document.uri,
                    "position": params.range.start,
                }),
            ),
        ]
        .into_iter()
        .map(|(title, command, argument)| {
            CodeActionOrCommand::CodeAction(CodeAction {
                title: title.to_owned(),
                kind: Some(CodeActionKind::new(KIND)),
                command: Some(Command {
                    title: title.to_owned(),
                    command: command.to_owned(),
                    arguments: Some(vec![argument]),
                }),
                ..CodeAction::default()
            })
        })
        .collect()
    }

    pub(super) fn cancel_confirmations(&self) {
        self.shutting_down.send_replace(true);
    }
}

pub(super) fn enabled_argument(args: &[Value], name: &str) -> bool {
    args.iter().any(|argument| argument[name] == true)
}

impl Backend {
    pub(super) async fn drop_indexes_command(
        &self,
        args: &[Value],
    ) -> jsonrpc::Result<Option<Value>> {
        let confirm = enabled_argument(args, "confirm");
        if confirm && !self.confirm_index_drop().await? {
            return Ok(None);
        }
        let count = self
            .drop_saved_indexes()
            .await
            .map_err(|message| presentation_error(&message))?;
        let message = format!("Cleared {count} index databases.");
        if confirm {
            self.client.show_message(MessageType::INFO, &message).await;
        }
        Ok(Some(json!(message)))
    }

    async fn confirm_index_drop(&self) -> jsonrpc::Result<bool> {
        let action = MessageActionItem {
            title: CLEAR.to_owned(),
            properties: HashMap::new(),
        };
        let mut shutdown = self.editor_index_actions.shutting_down.subscribe();
        let confirmation = self.client.show_message_request(
            MessageType::WARNING,
            "Clear saved Tcl indexes, including caches shared by other projects?",
            Some(vec![action]),
        );
        let answer = tokio::select! {
            biased;
            _ = shutdown.wait_for(|stopping| *stopping) => return Ok(false),
            answer = crate::rt::timeout(CONFIRMATION_TIMEOUT, confirmation) => answer,
        };
        let Ok(choice) = answer else {
            self.client
                .show_message(MessageType::WARNING, "Index clear confirmation expired.")
                .await;
            return Ok(false);
        };
        Ok(choice?.is_some_and(|choice| choice.title == CLEAR))
    }

    pub(super) async fn show_index_document(
        &self,
        name: &'static str,
        text: String,
    ) -> jsonrpc::Result<()> {
        let document = crate::rt::spawn_blocking(move || EditorDocument::write(name, &text))
            .await
            .map_err(|error| presentation_error(&error.to_string()))?
            .map_err(|error| presentation_error(&error.to_string()))?;
        let presented = if self
            .editor_index_actions
            .show_document
            .load(Ordering::Relaxed)
        {
            let uri = canonical_file_uri(&document.path)
                .ok_or_else(|| presentation_error("Could not resolve the report's file URI."))?;
            bounded_client_request(self.client.show_document(ShowDocumentParams {
                uri,
                external: Some(false),
                take_focus: Some(true),
                selection: None,
            }))
            .await?
        } else {
            false
        };
        let location = (!presented).then(|| document.path.display().to_string());
        self.editor_index_actions
            .documents
            .lock()
            .await
            .push(document);
        if let Some(location) = location {
            self.client
                .show_message(
                    MessageType::INFO,
                    format!("Open {location} in your editor."),
                )
                .await;
        }
        Ok(())
    }
}

fn presentation_error(message: &str) -> jsonrpc::Error {
    jsonrpc::Error {
        code: jsonrpc::ErrorCode::InternalError,
        message: message.to_owned().into(),
        data: None,
    }
}

/// Keep an explicitly opened report available until the LSP session ends.
struct EditorDocument {
    directory: PathBuf,
    path: PathBuf,
}

impl EditorDocument {
    fn write(name: &str, text: &str) -> io::Result<Self> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let nanos = UNIX_EPOCH.elapsed().map_or(0, |time| time.as_nanos());
        let pid = std::process::id();
        let directory =
            std::env::temp_dir().join(format!("tcl-lsp-report-{pid}-{nanos}-{sequence}"));
        let mut builder = DirBuilder::new();
        builder.recursive(false);
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
            builder.mode(0o700);
            options.mode(0o600);
        }
        builder.create(&directory)?;
        let path = directory.join(name);
        let document = Self { directory, path };
        options
            .write(true)
            .create_new(true)
            .open(&document.path)?
            .write_all(text.as_bytes())?;
        Ok(document)
    }
}

impl Drop for EditorDocument {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}
