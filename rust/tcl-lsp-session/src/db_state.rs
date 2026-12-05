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

//! The language server database, its document inputs and publication guards.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ls_types::Uri;
use tcl_model::input::ResolvedAnalysisInput;
use tokio::sync::Mutex;

use crate::source_inputs::matches_source_input;
use crate::tracked_locks::TrackedMutex;

/// Currency receipt for results read from a locked session database.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DatabaseRevision(salsa::Revision);

impl DatabaseRevision {
    /// Capture the revision while holding the database side of the transaction.
    #[must_use]
    pub fn capture(db: &tcl_lsp_db::TclDatabase) -> Self {
        Self(tcl_lsp_db::database_revision(db))
    }

    /// Check whether the transaction still reads the captured database state.
    #[must_use]
    pub fn is_current(self, db: &tcl_lsp_db::TclDatabase) -> bool {
        self == Self::capture(db)
    }
}

impl std::fmt::Debug for DatabaseRevision {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, output)
    }
}

/// The tracked source handle selected for an analysis input read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TrackedSourceReceipt(tcl_lsp_db::SourceFile);

impl From<tcl_lsp_db::SourceFile> for TrackedSourceReceipt {
    fn from(file: tcl_lsp_db::SourceFile) -> Self {
        Self(file)
    }
}

impl TrackedSourceReceipt {
    /// Whether this receipt still names the supplied live handle.
    #[must_use]
    pub fn matches_file(self, file: tcl_lsp_db::SourceFile) -> bool {
        self.0 == file
    }

    /// Recover the handle for host code that already works with database inputs.
    #[must_use]
    pub fn into_db_file(self) -> tcl_lsp_db::SourceFile {
        self.0
    }
}

/// Database inputs share one session and retain their original lock boundaries.
pub struct DbState {
    /// Per-folder salsa `AnalyserConfig` input handles, present only for folders
    /// that override the disabled-diagnostics set or non-ASCII mode.  The
    /// diagnostics path resolves the handle by longest prefix so a folder's
    /// W-code suppression reaches the cached `file_analysis` query, not just the
    /// server-side lift.  Folders without such overrides fall back to
    /// [`crate::db_state::DbState::db_config`].
    pub folder_db_configs: Arc<Mutex<Vec<(Uri, tcl_lsp_db::AnalyserConfig)>>>,

    /// Retired per-folder `AnalyserConfig` handles, keyed by folder URI.
    ///
    /// The `AnalyserConfig` half of [`crate::db_state::DbState::db_tombstones`], and there for
    /// the same reason: a folder whose override set empties (or which leaves the
    /// workspace) drops its handle, and re-enabling an override would allocate a
    /// second one salsa can never reclaim.  A `.tcl-lsp.ini` watcher re-pulls the
    /// whole layered config on every save, so the churn is per keystroke-save,
    /// not per session.
    pub folder_db_config_tombstones: Arc<Mutex<HashMap<Uri, tcl_lsp_db::AnalyserConfig>>>,

    /// Serialises analyser-input mutations with the final standalone-index
    /// epoch check and replacement. Writers hold this across the mutation and
    /// epoch bump; seed publishers hold a reader through their no-await commit.
    pub analyser_inputs_gate: Arc<tokio::sync::RwLock<()>>,

    /// Incremental query database (salsa 0.28) — the single memoised store of
    /// derived facts that is replacing the hand-maintained caches above.  The
    /// `db` handle is the write side (set inputs); reads clone it onto a
    /// worker thread and catch `salsa::Cancelled` when a newer edit supersedes
    /// the request.
    pub db: Arc<TrackedMutex<tcl_lsp_db::TclDatabase>>,

    /// Per-URI salsa `SourceFile` input handles — the input-of-record the
    /// query graph reads.  Kept current by `did_open` / `did_change`.
    pub db_files: Arc<TrackedMutex<HashMap<Uri, tcl_lsp_db::SourceFile>>>,

    /// Retired `SourceFile` handles, keyed by the URI they belonged to.
    ///
    /// Salsa never reclaims an input: `SourceFile::new` only ever allocates, so
    /// a URI that is removed and later re-created would strand its old input —
    /// full text and every memo keyed on it — for the process's life.  A watched
    /// `DELETED`→`CREATED` pair (a `git checkout` retriggers one per file), an
    /// untitled buffer closing, a workspace folder being removed and re-added,
    /// and a rename's `retire_renamed_uri` all take that path.
    ///
    /// So a removal *retires* the handle here with its payload cleared instead
    /// of dropping it, and `db_set_source` revives it rather than
    /// allocating a second one.  The cost is one input per distinct URI the
    /// session ever saw, each holding near-nothing while retired.  Retired
    /// handles are never in `db_files`, so they never reach the salsa
    /// [`tcl_lsp_db::Project`] file set either.
    pub db_tombstones: Arc<Mutex<HashMap<Uri, tcl_lsp_db::SourceFile>>>,

    /// URIs admitted to the Salsa project. An edited open orphan keeps its
    /// local `db_files` handle but is deliberately absent here, so its dead
    /// path cannot contribute cross-document facts.
    pub db_project_members: Arc<Mutex<HashSet<Uri>>>,

    /// The salsa `Project` input — the cross-document workspace file set,
    /// re-set only when `db_project_members` changes.
    /// `None` until the first document is tracked.
    pub db_project: Arc<Mutex<Option<tcl_lsp_db::Project>>>,

    /// The salsa `AnalyserConfig` input (disabled diagnostics + non-ASCII
    /// mode); `set_*` on `workspace/didChangeConfiguration`.  Used as the
    /// fallback when no per-folder override applies to the document.
    pub db_config: Arc<Mutex<tcl_lsp_db::AnalyserConfig>>,
}

impl DbState {
    /// Start the session database with the host's semantic-token contributors
    /// and default diagnostic skip.
    #[must_use]
    pub fn with_token_highlighter(
        highlighter: tcl_ide_tokens::semantic_tokens::TokenHighlighter<'static>,
        disabled_diagnostics: Vec<String>,
    ) -> Self {
        Self::new(
            tcl_lsp_db::TclDatabase::with_token_highlighter(highlighter),
            disabled_diagnostics,
        )
    }

    /// Install the supplied database and initialise its analyser inputs.
    #[must_use]
    pub fn new(db: tcl_lsp_db::TclDatabase, disabled_diagnostics: Vec<String>) -> Self {
        let config = tcl_lsp_db::AnalyserConfig::new(
            &db,
            disabled_diagnostics,
            tcl_diagnostics::analyser::NonAsciiMode::Default,
            Vec::new(),
            None,
            None,
            0,
            Vec::new(),
            Vec::new(),
        );
        Self {
            folder_db_configs: Arc::new(Mutex::new(Vec::new())),
            folder_db_config_tombstones: Arc::new(Mutex::new(HashMap::new())),
            analyser_inputs_gate: Arc::new(tokio::sync::RwLock::new(())),
            db: Arc::new(TrackedMutex::new("db", db)),
            db_files: Arc::new(TrackedMutex::new("db_files", HashMap::new())),
            db_tombstones: Arc::new(Mutex::new(HashMap::new())),
            db_project_members: Arc::new(Mutex::new(HashSet::new())),
            db_project: Arc::new(Mutex::new(None)),
            db_config: Arc::new(Mutex::new(config)),
        }
    }

    /// Read the exact analysis input for the tracked text and dialect at `uri`.
    ///
    /// When an expected source is supplied, compare its handle before resolving
    /// configuration or taking a snapshot. The snapshot is released before
    /// the caller resumes its document currency checks.
    pub async fn tracked_source_analysis_input(
        &self,
        uri: &Uri,
        source: &str,
        dialect: &str,
        expected: Option<TrackedSourceReceipt>,
        site: &'static str,
    ) -> Option<(TrackedSourceReceipt, Arc<ResolvedAnalysisInput>)> {
        let file = self.db_files.lock().await.get(uri).copied()?;
        if expected.is_some_and(|expected| file != expected.0) {
            return None;
        }
        let config = self.resolved_db_config(uri).await;
        let db = self.db.snapshot(site).await;
        if !matches_source_input(&db, file, source, dialect) {
            return None;
        }
        let input = tcl_lsp_db::document_analysis_input(&*db, file, config).ok()?;
        drop(db);
        Some((TrackedSourceReceipt(file), input))
    }

    /// Advance the tracked inputs for a changed sidecar stub and return the affected URIs.
    pub async fn invalidate_sidecar_stubs(&self) -> Vec<Uri> {
        use salsa::Setter as _;
        let mut db = self.db.lock().await;
        let files = self.db_files.lock().await;
        let mut uris = Vec::with_capacity(files.len());
        for (uri, file) in files.iter() {
            let next = file.sidecar_stubs_epoch(&*db).wrapping_add(1);
            file.set_sidecar_stubs_epoch(&mut *db).to(next);
            uris.push(uri.clone());
        }
        uris
    }

    /// Bring the database's pack overlay input to the registry's current epoch.
    pub async fn sync_overlay_epoch(&self) {
        let epoch = tcl_registry::overlay_epoch();
        let mut db = self.db.lock().await;
        tcl_lsp_db::set_overlay_epoch(&mut db, epoch);
    }
}

/// Sync the query database with the process's current pack evaluator epoch.
/// The database setter invalidates analysis only when the epoch changed.
pub async fn sync_evaluator_epoch(db: &TrackedMutex<tcl_lsp_db::TclDatabase>) {
    let epoch = tcl_registry::pack_hooks::evaluator_epoch();
    let mut db = db.lock().await;
    tcl_lsp_db::set_evaluator_epoch(&mut db, epoch);
}

/// Build source advice from the analysis's retained registry and exact text.
#[must_use]
pub fn retained_source_unit(
    source: &str,
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
) -> Option<tcl_compiler::compilation_unit::CompilationUnit> {
    let registry = analysis.resolved_registry()?;
    tcl_lsp_db::compilation_unit_uncached_from_analysis(source, registry, analysis, None)
}

/// Currency of document reads across the sidecar-stub publication barrier.
pub struct SidecarRevision(std::sync::atomic::AtomicBool);

impl Default for SidecarRevision {
    fn default() -> Self {
        Self(std::sync::atomic::AtomicBool::new(true))
    }
}

impl SidecarRevision {
    /// Start a revision whose database inputs are still being published.
    #[must_use]
    pub const fn unpublished() -> Self {
        Self(std::sync::atomic::AtomicBool::new(false))
    }

    /// Whether reads captured under this revision can be used.
    #[must_use]
    pub fn is_published_current(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Invalidate work captured under this revision before replacing it.
    pub fn retire(&self) {
        self.0.store(false, std::sync::atomic::Ordering::Release);
    }

    /// Admit reads after the owner finishes publishing this revision.
    pub fn complete_invalidation(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}
