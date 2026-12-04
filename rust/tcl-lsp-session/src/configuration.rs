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

//! Editor settings requests and reload ordering for an LSP session.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ls_types::{ConfigurationItem, MessageType, Uri};
use serde_json::{Map, Value};
use tcl_session::feature_toggles::FeatureToggles;

use crate::Session;
use crate::client_sink::{CLIENT_REQUEST_TIMEOUT, ClientError, ClientResult};

/// Live global feature toggles for one editor connection.
#[derive(Default)]
pub struct FeatureToggleState {
    toggles: tokio::sync::Mutex<FeatureToggles>,
}

impl FeatureToggleState {
    /// Merge the explicitly supplied flags from the editor's `features` object.
    pub async fn apply(&self, features: &Map<String, Value>) {
        self.toggles.lock().await.apply(features);
    }

    /// Apply a flag supplied by a dedicated settings section.
    pub async fn set_flag(&self, feature: &str, enabled: bool) {
        self.toggles.lock().await.set_flag(feature, enabled);
    }

    /// Read the global settings before resolving any folder overrides.
    pub async fn snapshot(&self) -> FeatureToggles {
        self.toggles.lock().await.clone()
    }

    /// Check a feature for a request without a document scope.
    pub async fn is_enabled(&self, feature: &str) -> bool {
        self.toggles.lock().await.is_enabled(feature)
    }
}

// The window absorbs a settings-dialog burst while keeping a single toggle responsive.
const CONFIG_RELOAD_DEBOUNCE: Duration = Duration::from_millis(150);

#[derive(Default)]
struct ReloadSlot {
    dirty: bool,
    running: bool,
}

/// Runs one settings reload at a time and folds queued changes into the next pull.
#[derive(Default)]
pub struct ConfigurationReload {
    slot: Mutex<ReloadSlot>,
}

/// Failure of the reload itself or its executor task.
#[derive(Debug)]
pub enum ReloadFailure<E> {
    /// Applying a set of editor settings failed.
    Apply(E),
    /// The executor could not finish the coalesced reload.
    Worker(crate::rt::JoinError),
}

impl ConfigurationReload {
    /// Accept a settings notification. The session keeps running the reload
    /// after the caller stops waiting, so accepted changes are still applied.
    ///
    /// A failed reload returns its error after any queued change has run.
    pub async fn run<E, F>(
        self: &Arc<Self>,
        mut reload: impl FnMut() -> F + Send + 'static,
    ) -> Result<(), ReloadFailure<E>>
    where
        E: Send + Unpin + 'static,
        F: Future<Output = Result<(), E>> + Send + 'static,
    {
        let Some(mut leader) = self.begin() else {
            return Ok(());
        };
        crate::rt::spawn(async move {
            let mut failure = None;
            loop {
                crate::rt::sleep(CONFIG_RELOAD_DEBOUNCE).await;
                if !leader.take_pending() {
                    return failure.map_or(Ok(()), Err);
                }
                if let Err(error) = reload().await {
                    failure.get_or_insert(error);
                }
            }
        })
        .await
        .map_err(ReloadFailure::Worker)?
        .map_err(ReloadFailure::Apply)
    }

    fn begin(self: &Arc<Self>) -> Option<ReloadLeader> {
        let mut slot = self.slot();
        slot.dirty = true;
        if slot.running {
            return None;
        }
        slot.running = true;
        Some(ReloadLeader {
            reload: Arc::clone(self),
            active: true,
        })
    }

    fn slot(&self) -> MutexGuard<'_, ReloadSlot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct ReloadLeader {
    reload: Arc<ConfigurationReload>,
    active: bool,
}

impl ReloadLeader {
    fn take_pending(&mut self) -> bool {
        let mut slot = self.reload.slot();
        if std::mem::take(&mut slot.dirty) {
            return true;
        }
        slot.running = false;
        self.active = false;
        false
    }
}

impl Drop for ReloadLeader {
    fn drop(&mut self) {
        if self.active {
            self.reload.slot().running = false;
        }
    }
}

impl<D, P, C> Session<D, P, C> {
    /// Pull the selected editor scopes with a bounded wait. The server can
    /// retain its previous settings when the client declines or times out.
    pub async fn request_configuration(
        &self,
        items: Vec<ConfigurationItem>,
    ) -> ClientResult<Vec<Value>> {
        match crate::rt::timeout(CLIENT_REQUEST_TIMEOUT, self.client.configuration(items)).await {
            Ok(result) => result,
            Err(_elapsed) => {
                let message = format!(
                    "tcl-lsp: the editor did not answer workspace/configuration within {}s; \
                     keeping the previous settings so a later pull can retry.",
                    CLIENT_REQUEST_TIMEOUT.as_secs()
                );
                eprintln!("{message}");
                self.client
                    .log_message(MessageType::WARNING, message.clone())
                    .await;
                Err(ClientError::new(
                    -32603,
                    "Internal error",
                    message.into(),
                    None,
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests;

impl<D, P, C> Session<D, P, C> {
    /// Resolve the session flags overlaid with the deepest containing folder's settings.
    pub async fn resolved_feature_toggles(&self, uri: Option<&Uri>) -> FeatureToggles {
        let global = self.feature_toggles.snapshot().await;
        let Some(uri) = uri else { return global };
        let configs = self.folder_configs.lock().await;
        let folder = tcl_session::dialects::longest_folder_match(
            uri.as_str(),
            configs
                .iter()
                .map(|(folder, config)| (folder.as_str(), config)),
        );
        match folder {
            Some(folder) => global.overlaid_with(&folder.feature_toggles),
            None => global,
        }
    }
}
