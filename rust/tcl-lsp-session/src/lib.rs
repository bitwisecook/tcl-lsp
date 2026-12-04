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

//! Session services shared by language server handlers and host transports.

#![recursion_limit = "256"]
#![forbid(unsafe_code)]

pub mod analyser_inputs;
pub mod analysis_cooperation;
pub mod client_sink;
pub mod configuration;
mod database_queries;
pub mod db_state;
pub mod diagnostic_queries;
pub mod diagnostic_read_cancellation;
pub mod dialect_state;
pub mod document_path;
pub mod document_requests;
pub mod document_store;
pub mod edit_order;
pub mod environment_notice;
pub mod factory_sources;
pub mod folder_settings;
pub mod fresh_analysis_cache;
pub mod live_publication;
pub mod pack_state;
pub mod path_glob;
pub mod policy_layers;
pub mod positions;
pub mod project_configuration;
pub mod proposal_diagnostics;
pub mod provider_sources;
pub mod recovery_source;
pub mod request_admission;
pub mod rt;
pub mod serve_error;
pub mod setting_parsers;
pub mod source_inputs;
pub mod source_publication;
pub mod token_refresh;
pub mod token_state;
pub mod tracked_locks;
pub mod vfs;
pub mod workspace_evidence;
pub mod workspace_state;

use std::sync::Arc;

use client_sink::ClientSink;
use configuration::{ConfigurationReload, FeatureToggleState};
use db_state::DbState;
use dialect_state::DialectState;
use document_store::DocumentStore;
use edit_order::EditOrder;
use environment_notice::EnvironmentNotice;
use folder_settings::FolderConfig;
use live_publication::LivePublication;
use ls_types::Uri;
use pack_state::PackState;
use token_state::TokenState;
use vfs::SourceStore;
use workspace_state::WorkspaceState;

/// Live document, client and database services for one editor connection.
pub struct Session<D, P, C> {
    /// Outbound editor messages and requests.
    pub client: Arc<dyn ClientSink>,
    /// Source provider chosen by the native, browser or WASI host.
    pub store: Arc<dyn SourceStore>,
    /// Open buffers, retained by background workers when necessary.
    pub documents: Arc<DocumentStore<D>>,
    /// Sequences document notifications and their request barriers.
    pub edit_order: EditOrder,
    /// Coordinates live source and index publication across documents and workspace.
    pub live_publication: LivePublication,
    /// Tracked source inputs and the database publication gates.
    pub database: DbState,
    /// Semantic token results, convergence claims and editor refresh state.
    pub tokens: TokenState,
    /// Project indexing and scan readiness.
    pub workspace: WorkspaceState,
    /// Dialect configuration and overrides for this editor connection.
    pub dialects: DialectState,
    /// The published workspace pack set and its watcher registrations.
    pub packs: PackState<P>,
    /// Configuration and dismissal state for tool environment notices.
    pub environment_notice: Arc<EnvironmentNotice>,
    /// Global editor feature settings for this connection.
    pub feature_toggles: FeatureToggleState,
    /// Overrides from the editor and project settings for each workspace folder.
    pub folder_configs: Arc<tokio::sync::Mutex<Vec<(Uri, FolderConfig)>>>,
    /// Coalesces bursts of settings changes for this editor connection.
    pub configuration_reload: Arc<ConfigurationReload>,
    /// Retained fresh and structure-only analyses for current source inputs.
    pub fresh_analysis_cache: std::sync::Mutex<C>,
    /// Conditional recovery names keyed by the current workspace and source inputs.
    pub recovery_names: Arc<tokio::sync::Mutex<recovery_source::RecoveryNameCache>>,
}

impl<D, P: Default, C: Default> Session<D, P, C> {
    /// Start with an empty open-document map and the host's database inputs.
    #[must_use]
    pub fn new(
        client: Arc<dyn ClientSink>,
        store: Arc<dyn SourceStore>,
        database: DbState,
        workspace_index: tcl_ide_workspace::workspace_index::WorkspaceIndex,
        environment_notice: Arc<EnvironmentNotice>,
    ) -> Self {
        Self {
            client,
            store,
            documents: Arc::new(DocumentStore::default()),
            edit_order: EditOrder::default(),
            live_publication: LivePublication::default(),
            database,
            tokens: TokenState::default(),
            workspace: WorkspaceState::new(workspace_index),
            dialects: DialectState::new(),
            packs: PackState::default(),
            environment_notice,
            feature_toggles: FeatureToggleState::default(),
            folder_configs: Arc::new(tokio::sync::Mutex::new(Vec::new())),
            configuration_reload: Arc::default(),
            fresh_analysis_cache: std::sync::Mutex::default(),
            recovery_names: Arc::new(tokio::sync::Mutex::new(
                recovery_source::RecoveryNameCache::default(),
            )),
        }
    }
}
