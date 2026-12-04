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
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ls_types::{ConfigurationItem, MessageType};
use serde_json::Value;

use crate::Session;
use crate::client_sink::{CLIENT_REQUEST_TIMEOUT, ClientError, ClientResult};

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

impl ConfigurationReload {
    /// Reload after a settings notification. The active caller pulls the
    /// latest inputs, including changes delivered while a previous pull ran.
    ///
    /// A failed reload returns its error after any queued change has run.
    pub async fn run<E, F: Future<Output = Result<(), E>>>(
        &self,
        mut reload: impl FnMut() -> F,
    ) -> Result<(), E> {
        let Some(mut leader) = self.begin() else {
            return Ok(());
        };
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
    }

    fn begin(&self) -> Option<ReloadLeader<'_>> {
        let mut slot = self.slot();
        slot.dirty = true;
        if slot.running {
            return None;
        }
        slot.running = true;
        Some(ReloadLeader {
            reload: self,
            active: true,
        })
    }

    fn slot(&self) -> MutexGuard<'_, ReloadSlot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct ReloadLeader<'a> {
    reload: &'a ConfigurationReload,
    active: bool,
}

impl ReloadLeader<'_> {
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

impl Drop for ReloadLeader<'_> {
    fn drop(&mut self) {
        if self.active {
            self.reload.slot().running = false;
        }
    }
}

impl<D> Session<D> {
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
