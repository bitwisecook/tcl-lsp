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

//! Workspace indexing and readiness shared by the language server handlers.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use ls_types::Uri;
use tcl_ide_workspace::tcl_install;
use tcl_ide_workspace::workspace_index::{NamespaceExportSnapshot, WorkspaceIndex};
use tokio::sync::Mutex;

use crate::tracked_locks::TrackedRwLock;

// The default whole-session budget for on-disk scans (issue #2021).
// Open documents are always indexed.
const WORKSPACE_SCAN_FILE_CAP: usize = 2000;

/// Tcl package and autoload queries over the session's selected sources.
pub type PackageResolver =
    tcl_ide_workspace::package_resolver::PackageResolver<LoaderIndexAnalyser>;

/// Compiler analysis for a selected package index source.
#[derive(Debug)]
pub struct LoaderIndexAnalyser;

impl tcl_ide_workspace::package_resolver::LoaderIndexAnalysis for LoaderIndexAnalyser {
    fn analyse_index(
        source: &str,
        input: tcl_model::input::ResolvedAnalysisInput,
        structure_only: bool,
    ) -> tcl_diagnostics::analyser::AnalysisResult {
        let profile = input.analyser_profile();
        let analyser = tcl_diagnostics::analyser::Analyser::new().with_resolved_input(input);
        let mut analyser = if structure_only {
            analyser.structure_only()
        } else {
            analyser
        };
        analyser.analyse(source, profile.name)
    }
}

/// The workspace roots, index and publication gates belonging to one session.
pub struct WorkspaceState {
    /// Workspace folder roots received from `initialize` /
    /// `workspace/didChangeWorkspaceFolders`.  Stored as
    /// `Uri` (typically `file://...` directories).
    /// The folder list
    /// supports cross-document features (workspace symbols
    /// already walks every cached document).
    pub workspace_folders: Mutex<Vec<Uri>>,
    /// Cross-document proc / class definition index, maintained
    /// incrementally as documents open / change / close.  Lets
    /// completion enumerate procs from sibling files.
    /// `Arc` so the detached diagnostics task can update it off the event loop.
    pub workspace_index: Arc<TrackedRwLock<WorkspaceIndex>>,
    /// Tcl package database scanned from the workspace + `TCLLIBPATH`: the
    /// `pkgIndex.tcl` / `tclIndex` index used to resolve a `package require`
    /// to the files it loads (and transitively what *they* require). The
    /// diagnostics worker consults it to refine W120 — e.g. to see that a
    /// `package require myTkPackage` (transitively) pulls in Tk.
    /// Rebuilt by `scan_workspace_folders`.
    pub package_resolver: Arc<tokio::sync::RwLock<PackageResolver>>,
    /// Tcl installations discovered on disk and cached for this session. The
    /// package database uses them to find system-installed packages.
    pub discovered_tcl: Arc<OnceLock<Vec<tcl_install::TclInstallation>>>,
    /// Editor-provided `tclLsp.libraryPaths`. The package database combines these
    /// with the INI layers and discovered installations.
    pub editor_library_paths: Mutex<Vec<String>>,
    /// `tclLsp.workspaceScan.maxFiles`, the on-disk file budget shared across
    /// all roots. Changing it can trigger a new workspace scan.
    pub workspace_scan_max_files: Mutex<usize>,
    /// Held for the duration of every `scan_workspace_folders` call (the
    /// blocking tree walk + analysis that rebuilds `package_resolver`).
    /// `ensure_autoload_indexed` acquires (and immediately releases) this
    /// before consulting `package_resolver`, so a request that lands while a
    /// scan is in flight waits for that scan rather than reading a
    /// possibly-still-empty resolver — otherwise a rename / go-to-definition
    /// fired shortly after startup (or a workspace-folder / config change)
    /// could race the scan and silently find nothing, even though the same
    /// request moments later would have resolved correctly.
    pub workspace_scan_gate: tokio::sync::Mutex<()>,
    /// Released once the first `scan_workspace_folders` pass has completed —
    /// the "the scan has not started yet" half of the startup race
    /// `workspace_scan_gate` alone cannot cover.  See
    /// [`WorkspaceScanReadiness`].
    pub workspace_scan_ready: Arc<WorkspaceScanReadiness>,
    /// Serialises source rehoming with the publication and query paths that
    /// consume the rehomed namespace views. Concurrent requests share a
    /// reconciliation pass instead of each performing its own source walk.
    pub rehoming_gate: Arc<Mutex<()>>,
    /// Library files the autoload tier has merged into the workspace
    /// index on demand, so references / rename keep reaching them.  Cleared
    /// (and their index entries dropped) whenever the package database is
    /// rebuilt, so a `libraryPaths` change cannot leave stale library
    /// definitions behind.
    pub autoloaded_library_uris: Arc<Mutex<HashSet<String>>>,
    /// Per-document source-site namespace seeds currently merged into the
    /// index (`uri → sorted seeds`; `"::"` = the standalone view).  `source`
    /// evaluates a file in the caller's namespace, so a document sourced from
    /// `namespace eval ::x` is indexed under a `::x`-seeded analysis; this
    /// map records what is applied so [`Backend::refresh_source_rehoming`]
    /// only re-analyses on change, and so declaration-side queries can map a
    /// standalone name to its re-homed twin.
    ///
    /// URI retirement clears these retained namespace-seed records.
    pub rehomed_source_seeds: Arc<Mutex<HashMap<String, Vec<String>>>>,
    /// Oracle currency shared with every project-wide class-factory publisher.
    /// A standalone analysis carries this generation and holds a read guard
    /// through its index commit, so an older oracle can never overwrite facts
    /// published after the analysis started.
    pub class_factory_generation: Arc<tokio::sync::RwLock<u64>>,
}

impl WorkspaceState {
    /// Start with the workspace index configured by the host.
    #[must_use]
    pub fn new(index: WorkspaceIndex) -> Self {
        Self {
            workspace_folders: Mutex::new(Vec::new()),
            workspace_index: Arc::new(TrackedRwLock::new("workspace_index", index)),
            package_resolver: Arc::new(tokio::sync::RwLock::new(PackageResolver::new())),
            discovered_tcl: Arc::new(OnceLock::new()),
            editor_library_paths: Mutex::new(Vec::new()),
            workspace_scan_max_files: Mutex::new(WORKSPACE_SCAN_FILE_CAP),
            workspace_scan_gate: Mutex::new(()),
            workspace_scan_ready: Arc::new(WorkspaceScanReadiness::default()),
            rehoming_gate: Arc::new(Mutex::new(())),
            class_factory_generation: Arc::new(tokio::sync::RwLock::new(0)),
            autoloaded_library_uris: Arc::new(Mutex::new(HashSet::new())),
            rehomed_source_seeds: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Retain the current workspace namespace exports for a provider to use
    /// after releasing the index lock.
    pub async fn export_snapshot(&self) -> Arc<NamespaceExportSnapshot> {
        self.workspace_index.read().await.export_snapshot()
    }
}

/// Discover installations in the standard search locations. Blocking workers
/// use this to initialise the session's installation cache.
#[must_use]
pub fn discover_tcl_installations() -> Vec<tcl_install::TclInstallation> {
    tcl_install::discover(&tcl_install::default_search_bases())
}

/// One-shot readiness signal for the first workspace scan
/// pass.
///
/// The workspace scan gate lets a request wait out a scan that is
/// *already running*, which is enough for a handler reached long after
/// startup.  It is not enough at startup: `initialized` pulls the client
/// config and registers file watchers — two client round-trips — **before** it
/// starts the scan, and a request that lands in that window acquires a free
/// gate and answers against an empty index — the first `workspace/symbol`
/// query of a session returns nothing while the second, moments later, returns
/// the same file's symbols.  This signal is what a
/// cross-file handler waits on instead: it is only released once a scan has
/// actually completed, so "the scan has not begun yet" and "the scan is in
/// flight" both wait.
#[derive(Debug, Default)]
pub struct WorkspaceScanReadiness {
    complete: OneShotSignal,
    /// 0 while pending, 1 after a completed scan, 2 after startup failed.
    outcome: std::sync::atomic::AtomicU8,
    shutdown: OneShotSignal,
}

impl WorkspaceScanReadiness {
    /// Record that a scan pass has finished and wake every waiter.
    pub fn mark_complete(&self) {
        self.outcome.store(1, std::sync::atomic::Ordering::Release);
        self.complete.raise();
    }

    /// Whether a workspace scan has completed.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.outcome.load(std::sync::atomic::Ordering::Acquire) == 1
    }

    fn mark_failed(&self) {
        if self
            .outcome
            .compare_exchange(
                0,
                2,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .is_ok()
        {
            self.complete.raise();
        }
    }

    /// Signal cancellation for requests waiting on workspace startup.
    pub fn shutdown(&self) {
        self.shutdown.raise();
    }

    /// Wait until shutdown cancels workspace startup.
    pub async fn wait_for_shutdown(&self) {
        self.shutdown.wait().await;
    }

    /// Wake any pending request if startup ends before the first scan.
    #[must_use]
    pub const fn startup_guard(&self) -> WorkspaceStartupGuard<'_> {
        WorkspaceStartupGuard(self)
    }

    /// Wait until the initial scan succeeds or startup fails.
    pub async fn wait(&self) -> bool {
        self.complete.wait().await;
        self.is_complete()
    }
}

/// Wake startup waiters if `initialized` returns early or is cancelled.
pub struct WorkspaceStartupGuard<'a>(&'a WorkspaceScanReadiness);

impl Drop for WorkspaceStartupGuard<'_> {
    fn drop(&mut self) {
        self.0.mark_failed();
    }
}

/// A flag raised once, which tasks can wait for.
#[derive(Debug, Default)]
struct OneShotSignal {
    raised: std::sync::atomic::AtomicBool,
    notify: tokio::sync::Notify,
}

impl OneShotSignal {
    fn raise(&self) {
        self.raised
            .store(true, std::sync::atomic::Ordering::Release);
        self.notify.notify_waiters();
    }

    fn is_raised(&self) -> bool {
        self.raised.load(std::sync::atomic::Ordering::Acquire)
    }

    async fn wait(&self) {
        loop {
            let raised = self.notify.notified();
            tokio::pin!(raised);
            // Register before re-reading, so a raise landing between the
            // check and the await cannot be missed.
            raised.as_mut().enable();
            if self.is_raised() {
                return;
            }
            raised.await;
        }
    }
}
