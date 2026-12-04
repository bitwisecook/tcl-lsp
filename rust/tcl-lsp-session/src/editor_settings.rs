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

//! Live fallback and per-folder settings used by editor requests.

use ls_types::Uri;
use serde_json::Value;
use tokio::sync::Mutex;

use crate::Session;
use crate::folder_settings::{FolderConfig, signature_help_disabled_commands};

const DEFAULT_FORMATTING_WIDTH: u32 = 80;
const DEFAULT_STYLE_WIDTH: u32 = 120;

pub(crate) struct EditorSettings {
    signature_help_disabled_commands: Mutex<Vec<String>>,
    formatting_settings: Mutex<Value>,
    line_length: Mutex<u32>,
    style_line_length: Mutex<u32>,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            signature_help_disabled_commands: Mutex::new(Vec::new()),
            formatting_settings: Mutex::new(Value::Null),
            line_length: Mutex::new(DEFAULT_FORMATTING_WIDTH),
            style_line_length: Mutex::new(DEFAULT_STYLE_WIDTH),
        }
    }
}

impl<D, P, C> Session<D, P, C> {
    /// Apply document formatting settings and the source style width.
    pub async fn apply_formatting_and_style(&self, cfg: &Value) {
        if let Some(len) = cfg
            .get("formatting")
            .and_then(|f| f.get("lineLength"))
            .or_else(|| cfg.get("formatting").and_then(|f| f.get("maxLineLength")))
            .or_else(|| cfg.get("lineLength"))
            .and_then(serde_json::Value::as_u64)
        {
            *self.editor_settings.line_length.lock().await =
                u32::try_from(len).unwrap_or(DEFAULT_FORMATTING_WIDTH);
        }
        // The whole `tclLsp.formatting` section drives the formatter config
        // (indent size/style, brace/line-length, blank-line policy, …).
        if let Some(formatting) = cfg.get("formatting") {
            *self.editor_settings.formatting_settings.lock().await = formatting.clone();
        }
        // `tclLsp.style.lineLength` — the W111 threshold (distinct from the
        // formatter width above). A positive value replaces the default 120.
        if let Some(len) = cfg
            .get("style")
            .and_then(|s| s.get("lineLength"))
            .and_then(serde_json::Value::as_u64)
            .filter(|&len| len > 0)
        {
            *self.editor_settings.style_line_length.lock().await =
                u32::try_from(len).unwrap_or(DEFAULT_STYLE_WIDTH);
        }
    }

    /// Apply the global and editor signature-help fallback for all folders.
    pub async fn apply_signature_help_fallback(&self, signature_fallback_cfg: &Value) {
        // This fallback contains only the user-config and editor layers. Each
        // project INI is represented by its FolderConfig, so the primary
        // project's exclusions cannot bleed into a sibling root. An absent
        // section means the list was removed from every fallback layer; reset
        // unconditionally rather than latching stale exclusions after an edit.
        *self
            .editor_settings
            .signature_help_disabled_commands
            .lock()
            .await = signature_help_disabled_commands(signature_fallback_cfg).unwrap_or_default();
    }

    /// The session formatter width reported by effective configuration and INI export.
    pub async fn global_formatting_width(&self) -> u32 {
        *self.editor_settings.line_length.lock().await
    }

    /// Resolve the formatter line length for `uri` (per-folder override, else
    /// the global `tclLsp.formatting.lineLength`).
    pub async fn resolved_line_length(&self, uri: &Uri) -> u32 {
        let folder = self
            .folder_editor_value(uri, |folder| folder.line_length)
            .await;
        match folder {
            Some(len) => len,
            None => self.global_formatting_width().await,
        }
    }

    /// The resolved built-in signature-help exclusion list for `uri`: a
    /// folder override wins, else the process-global list.
    pub async fn resolved_signature_help_disabled_commands(&self, uri: &Uri) -> Vec<String> {
        let folder = self
            .folder_editor_value(uri, |folder| {
                folder.signature_help_disabled_commands.clone()
            })
            .await;
        match folder {
            Some(v) => v,
            None => self
                .editor_settings
                .signature_help_disabled_commands
                .lock()
                .await
                .clone(),
        }
    }

    /// The configured exclusions for a document, or the session defaults.
    pub async fn signature_disabled_for(&self, uri: Option<&Uri>) -> Vec<String> {
        match uri {
            Some(uri) => self.resolved_signature_help_disabled_commands(uri).await,
            None => self
                .editor_settings
                .signature_help_disabled_commands
                .lock()
                .await
                .clone(),
        }
    }

    /// The formatting section configured for the session.
    pub async fn global_formatting(&self) -> Value {
        self.editor_settings
            .formatting_settings
            .lock()
            .await
            .clone()
    }

    /// The resolved `tclLsp.formatting` settings object for `uri`: a folder
    /// override wins, else the process-global section (or `Null`).
    pub async fn resolved_formatting(&self, uri: &Uri) -> serde_json::Value {
        let folder = self
            .folder_editor_value(uri, |folder| folder.formatting.clone())
            .await;
        match folder {
            Some(v) => v,
            None => self.global_formatting().await,
        }
    }

    /// The resolved W111 source-style line length (`tclLsp.style.lineLength`)
    /// for `uri`: a folder override wins, else the process-global value.
    /// Distinct from [`Self::resolved_line_length`] (the formatter width).
    pub async fn resolved_style_line_length(&self, uri: &Uri) -> u32 {
        let folder = self
            .folder_editor_value(uri, |folder| folder.style_line_length)
            .await;
        match folder {
            Some(len) => len,
            None => *self.editor_settings.style_line_length.lock().await,
        }
    }

    async fn folder_editor_value<T>(
        &self,
        uri: &Uri,
        project: impl FnOnce(&FolderConfig) -> Option<T>,
    ) -> Option<T> {
        let configs = self.folder_configs.lock().await;
        tcl_session::dialects::longest_folder_match(
            uri.as_str(),
            configs
                .iter()
                .map(|(folder, config)| (folder.as_str(), config)),
        )
        .and_then(project)
    }
}
