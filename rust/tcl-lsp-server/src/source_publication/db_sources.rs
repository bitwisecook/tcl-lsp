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

//! The query database's source inputs and project membership.

use super::super::Backend;
#[cfg(test)]
use super::super::documents::{DocumentPathAdmission, DocumentSourceResult};
#[cfg(test)]
use super::super::vfs;
#[cfg(test)]
use super::{PublishedSourcePaths, project_source_admission};
#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
use tcl_lsp_session::project_configuration::sync_db_project_with_configurations;
#[cfg(test)]
use tcl_lsp_session::source_inputs::{remove_db_sources_locked, set_admitted_db_sources_locked};
use tower_lsp_server::ls_types::Uri;

impl Backend {
    /// Admit every source before applying a directly seeded test write.
    #[cfg(test)]
    fn set_db_sources_locked<'a>(
        db: &mut tcl_lsp_db::TclDatabase,
        files: &mut HashMap<Uri, tcl_lsp_db::SourceFile>,
        tombstones: &mut HashMap<Uri, tcl_lsp_db::SourceFile>,
        entries: impl IntoIterator<Item = (&'a Uri, &'a str, &'a str)>,
        store: &dyn vfs::SourceStore,
        published_paths: &PublishedSourcePaths,
    ) -> DocumentSourceResult<bool> {
        // Admit the complete write set before the first Salsa/tombstone mutation.
        let entries = entries
            .into_iter()
            .map(|(uri, text, dialect)| {
                Ok((DocumentPathAdmission::capture(uri, store)?, text, dialect))
            })
            .collect::<DocumentSourceResult<Vec<_>>>()?;
        let admissions = entries
            .iter()
            .map(|(admission, _, _)| admission)
            .collect::<Vec<_>>();
        DocumentPathAdmission::with_current(&admissions, store, || {
            set_admitted_db_sources_locked(
                db,
                files,
                tombstones,
                entries
                    .iter()
                    .map(|(admission, text, dialect)| (admission, *text, *dialect)),
                published_paths,
                project_source_admission,
            )
        })
        .map_err(Into::into)
    }

    /// Create or update a salsa `SourceFile` input in tests that need to seed
    /// the query graph directly.
    /// Lock order is always `db` → `db_files` → `db_tombstones` →
    /// `db_project_members` → `db_project`.
    ///
    /// Borrows the text rather than taking it by value: callers on the edit
    /// path hold the document snapshot's shared `Arc<str>` and must not have to
    /// own a separate copy of it.  The salsa `SourceFile::text` input is a
    /// `String`, so exactly one copy is made here.
    /// # INVARIANT (no wedged sessions): never hold a salsa snapshot across an await
    ///
    /// The `set_text` / `SourceFile` calls below take `&mut` on the database,
    /// which salsa 0.28 grants through `Storage::cancel_others`:
    ///
    /// ```text
    /// let mut clones = self.handle.coordinate.clones.lock();
    /// while *clones != 1 { clones = self.handle.coordinate.cvar.wait(clones); }
    /// ```
    ///
    /// That is a **blocking** condvar wait, on a Tokio worker thread, for every
    /// other `DatabaseImpl` clone in the process to be dropped. Called while
    /// holding the [`tcl_lsp_session::edit_order::EditOrder`] turn, then for as long as it waits:
    ///
    /// * `now_serving` does not advance, so every later document-sync
    ///   notification blocks in `wait_turn`;
    /// * every request handler blocks in [`Backend::edits_settled`] and holds
    ///   one of `DeferredConcurrency`'s four permits;
    /// * the server answers nothing, writes nothing, and burns no CPU, while
    ///   its stdin reader goes on draining input.
    ///
    /// That is the signature of a wedged session. Live setters therefore run
    /// after the turn is released and only once the snapshot census reaches
    /// zero; the same lifetime rule is mandatory for every clone. A
    /// `db.lock().await.clone()` anywhere in this crate must be **moved straight
    /// into the worker it was cloned for** and never held across an unrelated
    /// `.await`. `scratchpad`-style audits will not catch it either — the mutex
    /// is released the instant the clone is made, so it is invisible to a
    /// lock-guard analysis; it is the *clone* Salsa waits on.
    #[cfg(test)]
    pub(in super::super) async fn db_set_source(
        &self,
        uri: &Uri,
        text: &str,
        dialect: String,
    ) -> DocumentSourceResult<()> {
        let mut db = self.session.database.db.lock().await;
        let mut files = self.session.database.db_files.lock().await;
        let mut tombstones = self.session.database.db_tombstones.lock().await;
        let membership_changed = Self::set_db_sources_locked(
            &mut db,
            &mut files,
            &mut tombstones,
            std::iter::once((uri, text, dialect.as_str())),
            self.session.store.as_ref(),
            self.source_path_admissions.as_ref(),
        )?;
        let mut members = self.session.database.db_project_members.lock().await;
        let member_added = members.insert(uri.clone());
        drop(tombstones);
        let _: () = if membership_changed || member_added {
            // Membership changed — re-set the `Project` file set. A text-only
            // edit leaves it untouched (and does not backdate its aggregates).
            let mut project = self.session.database.db_project.lock().await;
            let global_config = *self.session.database.db_config.lock().await;
            let folder_configs = self.session.database.folder_db_configs.lock().await;
            sync_db_project_with_configurations(
                &mut db,
                &files,
                &members,
                &mut project,
                global_config,
                &folder_configs,
            );
        };
        Ok(())
    }

    /// Invalidate every tracked analysis after a sidecar-stub change. A source
    /// may inherit its nearest `<dialect>.tcl.stubs` from any ancestor, so the
    /// rare event deliberately advances every loaded source instead of trying
    /// to maintain a second, fallible ancestor dependency graph.
    pub(in super::super) async fn invalidate_sidecar_stubs(&self) {
        let inputs = self.session.database.analyser_inputs_gate.write().await;
        self.invalidate_diag_inputs();
        let sidecar_revision = {
            let mut cache = self
                .session
                .fresh_analysis_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cache.clear();
            cache.revision()
        };
        let tracked = self.session.database.invalidate_sidecar_stubs().await;
        self.session
            .fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .complete_sidecar_invalidation(&sidecar_revision);
        drop(inputs);
        let open: Vec<(Uri, String)> = {
            let docs = self
                .session
                .documents
                .lock("invalidate_sidecar_stubs")
                .await;
            tracked
                .into_iter()
                .filter_map(|uri| docs.get(&uri).map(|doc| (uri, doc.dialect.clone())))
                .collect()
        };
        for (uri, dialect) in open {
            self.reschedule_diagnostics(uri, dialect).await;
        }
    }

    /// Retire the salsa `SourceFile` input for `uri` (on `did_close`).  Lock
    /// order is `db` → `db_files` → `db_tombstones` →
    /// `db_project_members` → `db_project`, matching [`Self::db_set_source`].
    #[cfg(test)]
    pub(in super::super) async fn db_remove_source(&self, uri: &Uri) {
        let mut db = self.session.database.db.lock().await;
        let mut files = self.session.database.db_files.lock().await;
        let retired = {
            let mut tombstones = self.session.database.db_tombstones.lock().await;
            remove_db_sources_locked(
                &mut db,
                &mut files,
                &mut tombstones,
                std::iter::once(uri),
                self.source_path_admissions.as_ref(),
                project_source_admission,
            )
        };
        let mut members = self.session.database.db_project_members.lock().await;
        let member_removed = members.remove(uri);
        if retired || member_removed {
            let mut project = self.session.database.db_project.lock().await;
            let global_config = *self.session.database.db_config.lock().await;
            let folder_configs = self.session.database.folder_db_configs.lock().await;
            sync_db_project_with_configurations(
                &mut db,
                &files,
                &members,
                &mut project,
                global_config,
                &folder_configs,
            );
        }
    }
}
