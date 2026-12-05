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

//! Dialect settings retained for one editor connection.

use std::collections::HashMap;
use std::sync::Arc;

use ls_types::Uri;
use tcl_dialect::model::DEFAULT_ENVIRONMENT_ID;
use tcl_session::dialects;
use tokio::sync::Mutex;

/// Configured dialects, explicit overrides and warning state for an LSP session.
pub struct DialectState {
    /// Fallback dialect string used when ``did_open`` cannot derive
    /// one from the ``languageId`` and no per-session
    /// ``workspace/didChangeConfiguration`` has been received yet.
    /// Updated by ``did_change_configuration`` so editor reconfigures
    /// take effect for subsequently-opened documents.
    pub default_dialect: Arc<Mutex<String>>,
    /// Whether [`Self::default_dialect`] was set by an explicit
    /// `tclLsp.dialect` — a pulled/pushed configuration value or the
    /// `tcl-lsp.setDialect` command — rather than still being the built-in
    /// fallback.  Reported as `dialect_explicitly_set` by
    /// `tcl-lsp.getEffectiveConfig` so a caller tracing a surprising dialect can
    /// tell "nobody configured one" from "someone configured exactly this".
    pub default_dialect_explicit: Mutex<bool>,
    /// The configured `tclLsp.dialect` last warned about as naming no
    /// environment, so a value that persists across configuration pulls is
    /// reported once rather than on every pull.
    pub warned_session_dialect: Mutex<Option<String>>,
    /// A deliberate, temporary session dialect that outranks
    /// [`Self::default_dialect`] and is **immune to configuration**.
    ///
    /// The chat commands run a buffer under a fixed dialect (`f5-irules`) and
    /// restore the previous one afterwards.  Doing that by pushing a
    /// `didChangeConfiguration` that rewrote `default_dialect` would let the
    /// very next `workspace/configuration` pull re-apply the user's configured
    /// `tclLsp.dialect` and silently revert the override, giving it a lifetime
    /// of "until anything touches settings".  Held in its own slot, the
    /// override survives every pull and is cleared only by the command that set
    /// it (`tcl-lsp.setSessionDialect` with a `null` argument).
    ///
    /// Same *tier* as `default_dialect` — the last-resort fallback, below an
    /// explicit language id, a BIG-IP basename, and a folder override — so
    /// setting one changes nothing about which documents it can reach; it only
    /// changes how long it lasts.
    pub session_dialect_override: Arc<Mutex<Option<String>>>,
    /// Deliberate per-document dialect overrides, keyed by document URI
    /// string, installed by `tcl-lsp.setDocumentDialectOverride`.
    ///
    /// The strongest tier in the ladder: a host that names a URI and a dialect
    /// outright has made a choice no inference should second-guess, so this is
    /// consulted ahead of the language id, the BIG-IP basename, and the
    /// in-source `# tcl-dialect:` directive.  Every other override is either
    /// session-wide ([`Self::session_dialect_override`]) or folder-wide
    /// ([`Self::folder_dialects`]); re-tagging one buffer through either of
    /// those re-tags every other buffer with it, which is precisely what a
    /// per-document override must not do.
    ///
    /// Keyed by URI *string* rather than [`Uri`], matching how
    /// `folder_dialect_for` compares folder URIs.  Survives a document
    /// retirement: the entry belongs to the host session that installed it
    /// (the Spec Studio panel), not to any one `didOpen`/`didClose` cycle, and
    /// is removed only by a `null` argument to the command that set it.
    /// A per-document override is an analyser input even for a closed URI;
    /// mutations join the same epoch/gate as all other analyser inputs.
    pub document_dialect_overrides: Arc<Mutex<HashMap<String, String>>>,
    /// Optional per-folder dialect override map keyed on the
    /// folder URL prefix (typically `file://...`).  Populated
    /// from the `initializationOptions.folderDialects` JSON
    /// object when present.  Enables multi-folder workspaces
    /// with mixed dialects to parse correctly by selecting the
    /// longest-prefix folder's dialect when a document is
    /// opened.
    pub folder_dialects: Arc<Mutex<Vec<(Uri, String)>>>,
}

impl DialectState {
    pub(super) fn new() -> Self {
        Self {
            default_dialect: Arc::new(Mutex::new(DEFAULT_ENVIRONMENT_ID.to_owned())),
            default_dialect_explicit: Mutex::new(false),
            warned_session_dialect: Mutex::new(None),
            session_dialect_override: Arc::new(Mutex::new(None)),
            document_dialect_overrides: Arc::new(Mutex::new(HashMap::new())),
            folder_dialects: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

/// Whether the resolved document's authoring environment carries BIG-IP configuration.
#[must_use]
pub fn is_bigip_dialect(dialect: &str) -> bool {
    tcl_registry::model::static_document_context_for(dialect)
        .authoring_query()
        .carries("bigip")
}

/// Read the temporary override before consulting the configured fallback.
pub async fn session_dialect_from(
    session_override: &Mutex<Option<String>>,
    default_dialect: &Mutex<String>,
) -> String {
    let session_override = session_override.lock().await.clone();
    dialects::session_dialect_from(session_override, async {
        default_dialect.lock().await.clone()
    })
    .await
}

/// Snapshot the initialization overrides and configured folder dialects in
/// order, acquiring one lock at a time.
pub async fn merged_folder_dialect_overrides<Config>(
    folder_dialects: &Mutex<Vec<(Uri, String)>>,
    folder_configs: &Mutex<Vec<(Uri, Config)>>,
    configured_dialect: impl Fn(&Config) -> Option<&str>,
) -> Vec<(Uri, String)> {
    let overrides = folder_dialects.lock().await.clone();
    let from_config: Vec<(Uri, String)> = {
        let configs = folder_configs.lock().await;
        configs
            .iter()
            .filter_map(|(folder, config)| {
                configured_dialect(config).map(|dialect| (folder.clone(), dialect.to_owned()))
            })
            .collect()
    };
    dialects::merge_folder_dialect_overrides(overrides, from_config, |uri| uri.as_str())
}
