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

//! Reports computed on request: the pull path and the synchronous publish.

use std::collections::HashSet;
use std::sync::Arc;

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::compiler_checks::DiagCode;
use tower_lsp_server::ls_types::Uri;

use crate::{Backend, provider_source};

use super::command_refinement::{
    cross_file_arity_diagnostics, refine_workspace_index_w123, refine_workspace_w123,
    settle_cross_file_calls,
};

use super::package_refinement::refine_workspace_w120;
use super::{CrossFileCalls, PullRefinementInputs, SourceInheritance};

/// Monotonic `result_id` for the pull-diagnostic cache.  A fresh id each time a
/// document's diagnostics change lets a client's `previousResultId` be compared
/// for the `Unchanged` short-circuit.
pub(in super::super) fn next_pull_diag_result_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("pd-{id}")
}

impl Backend {
    /// Project callback signature advice for this exact supplied source and
    /// analysis, or `None` when `crossFileResolution` is off. The shared
    /// database projection retains original prefix/target evidence and source
    /// barriers; a missing producer cannot use nominal arities as a fallback.
    /// Header queries run on a worker because a cold project can demand each
    /// file's signature inventory.
    pub(in super::super) async fn project_callback_diagnostics_if(
        &self,
        cross_file_on: bool,
        source: &str,
        analysis: &Arc<AnalysisResult>,
        disabled: &HashSet<String>,
    ) -> Option<Vec<tcl_compiler::analyser::Diagnostic>> {
        // naming.database.original-project-callback-projection
        // docs/design/analysis/name-resolution-proofs/database-original-project-callback-projection.md
        if !cross_file_on {
            return None;
        }
        let sidecar_revision = self
            .fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .published_revision()?;
        // Resolve everything else *before* cloning the database, and clone it
        // only on the branch that immediately hands it to a worker.
        //
        // A salsa snapshot is not an ordinary handle. `set_text` (and creating a
        // `SourceFile`) goes through `Storage::cancel_others`, which parks on a
        // condvar until every **other** clone has been dropped — a blocking
        // wait, taken on a Tokio worker. Deferred publication waits for the
        // tracked census to become empty first, so a clone retained past its
        // query holds publication back and can stall every request handler in
        // the server.
        //
        // Holding one across an unrelated `.await` — the `db_project` lock, or
        // the whole function on the `None` branch — widens that window for no
        // benefit. Cloning last keeps the snapshot's life exactly the worker's.
        let project = *self.session.database.db_project.lock().await;
        let project = project?;
        let source = source.to_owned();
        let analysis = Arc::clone(analysis);
        let disabled = disabled.clone();
        let db = self
            .session
            .database
            .db
            .snapshot("project_callback_diagnostics_if")
            .await;
        crate::rt::spawn_blocking(move || {
            // The snapshot and retained analysis are read-only. Cancellation
            // discards this projection before any diagnostics are published.
            salsa::Cancelled::catch(std::panic::AssertUnwindSafe(|| {
                tcl_lsp_db::project_callback_diagnostics_for_analysis_with_inputs(
                    &*db,
                    project,
                    &source,
                    &analysis,
                    |code| disabled.contains(code),
                )
            }))
            .ok()
        })
        .await
        .ok()
        .flatten()
        .filter(|_| sidecar_revision.is_published_current())
    }

    /// Apply the workspace refinements the push path's
    /// `refine_and_lift_diagnostics` applies, so a pulled report matches a
    /// pushed one diagnostic for diagnostic:
    ///
    /// * **W120** — a package the workspace's
    ///   `pkgIndex.tcl` / `libraryPaths` prove is transitively provided, or
    ///   that an entry file / `source` ancestor already required.
    /// * **W123 from the package database** — an auto-loaded library command,
    ///   or an available package's defined command.
    /// * **W123 from the workspace index** — an exact source-owned Logical
    ///   command candidate at the current external header coordinate.
    ///
    /// The inherited-requires walk and the workspace-index read are both
    /// gated on there being something to refine, so a clean document pays
    /// neither the lock nor the `source`-graph walk.
    async fn refine_pull_analyser_diagnostics(
        &self,
        uri: &Uri,
        analyser_diags: Vec<tcl_compiler::analyser::Diagnostic>,
        analysis: &AnalysisResult,
        inputs: &PullRefinementInputs<'_>,
    ) -> Vec<tcl_compiler::analyser::Diagnostic> {
        let inheritance = if analyser_diags
            .iter()
            .any(|d| d.code == DiagCode::W120 || d.code == DiagCode::W123)
        {
            self.source_inheritance_for(uri, analysis).await
        } else {
            SourceInheritance::default()
        };
        // Settle this document's unresolved call sites against the
        // workspace index — the same lookup navigation uses — so the pull path
        // suppresses the same W123s and raises the same arity errors the push
        // path does. Both surfaces must agree; see
        // `published_analyser_diagnostics`.
        let has_math_w123 = analyser_diags.iter().any(|d| d.code == DiagCode::W123)
            && analysis
                .command_invocations
                .iter()
                .any(|invocation| invocation.is_mathfunc_call);
        let settled_calls = if analysis.unresolved_command_sites.is_empty() && !has_math_w123 {
            CrossFileCalls::default()
        } else {
            let index = self.session.workspace.workspace_index.read().await;
            let registry = self.registry_for_dialect(inputs.dialect.name).await;
            settle_cross_file_calls(&index, analysis, &registry, uri.as_str())
        };
        let dialects = provider_source::ProviderDialectSources::of(self);
        let provider_sources = provider_source::ProviderCaptureInputs {
            db: &self.session.database.db,
            files: &self.session.database.db_files,
            global: &self.session.database.db_config,
            folders: &self.session.database.folder_db_configs,
            store: &self.session.store,
            source_path_admissions: &self.source_path_admissions,
            dialects: &dialects,
            proposal: None,
        }
        .capture(
            &self.session.workspace.package_resolver,
            analyser_diags
                .iter()
                .any(|diagnostic| matches!(diagnostic.code, DiagCode::W120 | DiagCode::W123)),
        )
        .await;
        let provider_access = provider_source::ProviderSourceAccess::Supplied(&provider_sources);
        let analyser_diags = refine_workspace_w120(
            analyser_diags,
            analysis,
            &inheritance,
            &self.session.workspace.package_resolver,
            &provider_access,
        )
        .await;
        let analyser_diags = refine_workspace_w123(
            analyser_diags,
            analysis,
            &inheritance,
            &self.session.workspace.package_resolver,
            &provider_access,
            inputs.dialect,
        )
        .await;
        let mut out = refine_workspace_index_w123(analyser_diags, analysis, &settled_calls);
        out.extend(cross_file_arity_diagnostics(
            analysis,
            &settled_calls,
            |code| inputs.disabled.contains(code),
        ));
        out
    }

    /// The analyser diagnostics this document actually **publishes**: the
    /// analyser's own set put through every workspace pass the diagnostics
    /// pipeline applies — cross-file resolution when `crossFileResolution` is
    /// on, then the W120 and W123 refinements.
    ///
    /// This is the single answer both diagnostic-consuming surfaces must use.
    /// `textDocument/diagnostic` publishes it; `textDocument/codeAction` lifts
    /// quick-fixes from it.  Having code actions read `analysis.diagnostics`
    /// instead would let the server offer "Replace with 'ni'" over a perfectly
    /// good cross-file `Pi()` call *whose diagnostic it had already decided to
    /// suppress* — a quick-fix that rewrites working code into a syntax error
    /// (tclsh 8.6.16 / 9.0.4: `expr {ni() / acos(-1.0)}` → `missing operand`).
    /// One function, one verdict, so the two surfaces cannot drift apart.
    pub(in super::super) async fn published_analyser_diagnostics(
        &self,
        uri: &Uri,
        source: &str,
        analysis: &Arc<AnalysisResult>,
        dialect: &'static tcl_dialect::DialectProfile,
        disabled: &HashSet<String>,
    ) -> Vec<tcl_compiler::analyser::Diagnostic> {
        // Opt-in project callback arity: direct cross-file calls are settled
        // below against the workspace index for either toggle state. This pass
        // remains for callback metadata, which has no direct-call site to
        // settle. It is gathered only when `crossFileResolution` is enabled.
        // This is the same supplied-analysis projection used by the tracked
        // push query. Original source identity and known target barriers stay
        // with the shared database owner rather than a reporting arity map.
        let cross_file_on = self.cross_file_resolution_enabled(uri).await;
        let analyser_diags = self
            .project_callback_diagnostics_if(cross_file_on, source, analysis, disabled)
            .await
            .unwrap_or_else(|| analysis.diagnostics.clone());
        // Dialect overlap decisions belong to the shared diagnostic policy,
        // which retains the typed finding and its suppression reason for both
        // published reports and applicable code actions.
        self.refine_pull_analyser_diagnostics(
            uri,
            analyser_diags,
            analysis,
            &PullRefinementInputs { dialect, disabled },
        )
        .await
    }
}
