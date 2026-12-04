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

//! Session input custody for rename publication.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::Session;
use crate::db_state::SidecarRevision;
use crate::document_store::DocumentsGuard;
use crate::fresh_analysis_cache::FreshAnalysisCache;

/// Coherent analyser and sidecar inputs retained for a rename publication.
pub struct FileRenameInputSnapshot {
    /// Analyser input generation checked under the input gate.
    pub analyser_inputs_epoch: u64,
    /// Workspace class-factory generation paired with the analyser inputs.
    pub class_factory_generation: u64,
    sidecar_revision: Arc<SidecarRevision>,
}

/// Retain the input, factory and open-document guards through publication.
pub struct FileRenamePublicationGuards<'a, D> {
    _inputs: tokio::sync::RwLockReadGuard<'a, ()>,
    _factory: tokio::sync::RwLockReadGuard<'a, u64>,
    /// The live document map for the caller's publication checks.
    pub documents: DocumentsGuard<'a, D>,
}

/// The lock that must be awaited before retrying a rename publication.
pub enum FileRenamePublicationWait {
    /// The analyser input gate has an active or queued writer.
    Inputs,
    /// The class-factory generation has an active or queued writer.
    Factory,
    /// The open-document map is busy.
    Documents,
    /// A workspace index read could not be acquired.
    IndexRead,
    /// A workspace index write could not be acquired.
    IndexWrite,
}

impl<D, P, A: PartialEq, S: Clone> Session<D, P, FreshAnalysisCache<A, S>> {
    /// Capture the epoch and factory generation alongside the published sidecar revision.
    pub async fn file_rename_input_snapshot(
        &self,
        current_epoch: &AtomicU64,
    ) -> Option<FileRenameInputSnapshot> {
        let _inputs = self.database.analyser_inputs_gate.read().await;
        let factory_generation = self.workspace.class_factory_generation.read().await;
        let sidecar_revision = self
            .fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .published_revision()?;
        Some(FileRenameInputSnapshot {
            analyser_inputs_epoch: current_epoch.load(Ordering::Acquire),
            class_factory_generation: *factory_generation,
            sidecar_revision,
        })
    }

    /// Revalidate the captured inputs before trying to acquire the document map.
    /// Returns `Ok(None)` if the capture is stale.
    ///
    /// # Errors
    /// A contended lock identifies the wait the caller should perform before retrying.
    pub fn try_file_rename_publication_guards<'a>(
        &'a self,
        snapshot: &FileRenameInputSnapshot,
        current_epoch: &AtomicU64,
        site: &'static str,
    ) -> Result<Option<FileRenamePublicationGuards<'a, D>>, FileRenamePublicationWait> {
        let inputs = self
            .database
            .analyser_inputs_gate
            .try_read()
            .map_err(|_| FileRenamePublicationWait::Inputs)?;
        let factory = self
            .workspace
            .class_factory_generation
            .try_read()
            .map_err(|_| FileRenamePublicationWait::Factory)?;
        let sidecar_current = self
            .fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .published_revision_is_current(&snapshot.sidecar_revision);
        if current_epoch.load(Ordering::Acquire) != snapshot.analyser_inputs_epoch
            || *factory != snapshot.class_factory_generation
            || !sidecar_current
        {
            return Ok(None);
        }
        let documents = self
            .documents
            .try_lock(site)
            .ok_or(FileRenamePublicationWait::Documents)?;
        Ok(Some(FileRenamePublicationGuards {
            _inputs: inputs,
            _factory: factory,
            documents,
        }))
    }

    /// Wait on the contested lock alone, release it and yield before retrying.
    pub async fn wait_for_file_rename_publication(
        &self,
        wait: FileRenamePublicationWait,
        site: &'static str,
    ) where
        D: Send,
    {
        match wait {
            FileRenamePublicationWait::Inputs => {
                drop(self.database.analyser_inputs_gate.read().await);
            }
            FileRenamePublicationWait::Factory => {
                drop(self.workspace.class_factory_generation.read().await);
            }
            FileRenamePublicationWait::Documents => drop(self.documents.lock(site).await),
            FileRenamePublicationWait::IndexRead => {
                drop(self.workspace.workspace_index.read().await);
            }
            FileRenamePublicationWait::IndexWrite => {
                drop(self.workspace.workspace_index.write().await);
            }
        }
        crate::rt::yield_now().await;
    }
}
