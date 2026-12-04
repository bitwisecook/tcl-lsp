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

//! Base analysis and host reporting for the diagnostic passes.

use std::collections::HashSet;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;

use tcl_compiler::analyser::{AnalysisResult, NonAsciiMode};
use tcl_lsp_session::client_sink::ClientSink;
use tcl_lsp_session::diagnostic_queries::{
    DiagnosticReadFailure, read_compiler_diagnostics, read_project_diagnostics,
};
use tcl_lsp_session::diagnostic_read_cancellation::{self, DiagnosticReadCancellations};
use tcl_lsp_session::recovery_source::{
    RecoveryOptions, RecoveryWorkspace, compute_recovery_analysis, prepare_base_completeness_input,
    report_analysis_worker_panic,
};
use tcl_lsp_session::workspace_state::PackageResolver;
use tcl_registry::{CommandRegistry, model::OverlayMiss};

use super::{RecoveryWidenCtx, SalsaAnalysisCtx};
use crate::tracked_locks::cancellable_catch;

/// Base analysis: the cancellable salsa `file_analysis_incremental` query, off
/// the LSP event loop — the whole-file per-item walk that dominates the deep
/// pass and feeds *both* the workspace-independent fast tier and the deep tier.
/// `ctx.file` is `None` only if the salsa input is somehow absent; then fall
/// back to a direct (uncached) analyse.  The cross-file callback-arity pass is
/// a separate query ([`compute_project_diags_with_read_cancellations`]) so it can run concurrently with
/// this one and so the fast tier can publish before it.
///
/// `Continue(analysis)` carries the result; `Break(settled)` is the early return
/// for the deep pass — `Break(false)` on a genuine salsa cancellation (retry the
/// latest state), `Break(true)` on a deterministic worker panic (settle rather
/// than livelock the debounce loop).
pub(in super::super) async fn compute_base_analysis(
    client: &dyn ClientSink,
    ctx: &SalsaAnalysisCtx<'_>,
    disabled: &HashSet<String>,
    extra_commands: &HashSet<String>,
    non_ascii_mode: NonAsciiMode,
    recovery: &RecoveryWidenCtx<'_>,
) -> ControlFlow<bool, Arc<AnalysisResult>> {
    compute_base_analysis_with_read_cancellations(
        client,
        ctx,
        disabled,
        extra_commands,
        non_ascii_mode,
        recovery,
        None,
    )
    .await
}

pub(in super::super) async fn compute_base_analysis_with_read_cancellations(
    client: &dyn ClientSink,
    ctx: &SalsaAnalysisCtx<'_>,
    disabled: &HashSet<String>,
    extra_commands: &HashSet<String>,
    non_ascii_mode: NonAsciiMode,
    recovery: &RecoveryWidenCtx<'_>,
    cancellations: Option<&DiagnosticReadCancellations>,
) -> ControlFlow<bool, Arc<AnalysisResult>> {
    let &SalsaAnalysisCtx {
        db,
        uri,
        file,
        config,
        text,
        dialect,
    } = ctx;

    let options = RecoveryOptions {
        disabled,
        extra_commands,
        non_ascii_mode,
    };
    let prepared = prepare_base_completeness_input(ctx, options).await;

    // A document with an unclosed delimiter needs a wider "known command"
    // universe than the folder/global-scoped `extra_commands` salsa input
    // carries: the workspace's own procs/classes and the commands *this*
    // document's `package require`s resolve to (the recovery known-command
    // hierarchy — see `tcl_compiler::analyser::utils::recovery_known_commands`,
    // which this widens one layer up). Resolving that is real work (a
    // workspace-index read, package-database lookup + file reads) and is
    // inherently per-document — a document's own `package require`s decide
    // which package commands apply, which the shared, folder/global-scoped
    // salsa `AnalyserConfig` cannot express — so this bypasses the cached path
    // entirely and runs only when the original configured gate does not prove
    // completeness. Unknown parser/input is retained on the recovery path.
    if !prepared.original_document_is_complete(text) {
        let capture_sources = async {
            let sources = recovery
                .provider_capture
                .capture(recovery.package_resolver, true)
                .await;
            move |path: &Path, version, resolver: &PackageResolver| {
                sources.inventory(path, version, resolver)
            }
        };
        return Box::pin(compute_recovery_analysis(
            client,
            ctx,
            options,
            RecoveryWorkspace {
                cache: recovery.cache,
                registry: recovery.registry,
                workspace_index: recovery.workspace_index,
                package_resolver: recovery.package_resolver,
                prefer: recovery.prefer,
                capture_sources,
            },
            prepared,
        ))
        .await;
    }

    if let Some(file) = file {
        // Clone a fresh, short-lived snapshot for just this read and move it
        // into the worker; it drops when the read finishes, so it never holds
        // exclusive-access-blocking references across the debounce sleep.
        let snapshot = db.snapshot("compute_base_analysis").await;
        let cancellations = cancellations.cloned();
        let worker_cancellations = cancellations.clone();
        match crate::rt::spawn_blocking(move || {
            {
                cancellable_catch(&snapshot, || {
                    tcl_lsp_db::file_analysis_incremental(&*snapshot, file, config)
                })
                .inspect_err(|reason| {
                    diagnostic_read_cancellation::observe(worker_cancellations.as_ref(), reason);
                })
                .ok()
            }
        })
        .await
        {
            Ok(Some(analysis)) => ControlFlow::Continue(analysis),
            // A genuine salsa cancellation (a concurrent `set_text` on the
            // shared db) — don't publish; signal a retry of the document's
            // latest state.
            Ok(None) => ControlFlow::Break(false),
            // The worker PANICKED. A panic in the analysis pipeline is
            // deterministic for this document, so retrying it livelocks the
            // debounce loop (~20 failed analyses/second, diagnostics never
            // published). Treat the run as *settled* so the scheduler stops
            // re-marking the slot dirty; the document keeps its prior
            // diagnostics rather than spinning the CPU.
            Err(e) => {
                diagnostic_read_cancellation::terminal(cancellations.as_ref());
                report_analysis_worker_panic(client, uri, "incremental", &e).await;
                ControlFlow::Break(true)
            }
        }
    } else {
        let Some(analysis) = prepared.start_untracked_analysis(text, dialect) else {
            return ControlFlow::Break(true);
        };
        ControlFlow::Continue(analysis.await.unwrap_or_default())
    }
}

pub(super) async fn compute_project_diags_with_read_cancellations(
    ctx: &SalsaAnalysisCtx<'_>,
    project: Option<tcl_lsp_db::Project>,
    cancellations: Option<&DiagnosticReadCancellations>,
) -> ControlFlow<bool, Option<Vec<tcl_compiler::analyser::Diagnostic>>> {
    match read_project_diagnostics(ctx, project, cancellations).await {
        Ok(diagnostics) => ControlFlow::Continue(diagnostics),
        Err(DiagnosticReadFailure::Cancelled) => ControlFlow::Break(false),
        Err(DiagnosticReadFailure::Worker(error)) => {
            eprintln!(
                "tcl-lsp: cross-file diagnostics worker panicked for {} (is_panic={}); \
                 skipping this document's diagnostics to avoid a retry livelock",
                ctx.uri.as_str(),
                error.is_panic(),
            );
            ControlFlow::Break(true)
        }
    }
}

/// Log each distinct miss reported by the database on the compiler worker.
fn report_overlay_miss(miss: &OverlayMiss) {
    eprintln!("{}", overlay_miss_message(miss));
}

/// The log line for one overlay miss: which overlay, and what waits for it.
fn overlay_miss_message(miss: &OverlayMiss) -> String {
    format!(
        "tcl-lsp: {miss}; the compiler checks and optimisations wait for the packs to \
         install, and analysis and highlighting read the plain registry meanwhile"
    )
}

pub(super) async fn compute_compiler_diags_after_base_with_read_cancellations(
    ctx: &SalsaAnalysisCtx<'_>,
    registry: &Arc<CommandRegistry>,
    generic_variable_patterns: Option<&[String]>,
    base: impl std::future::Future<Output = ControlFlow<bool, Arc<AnalysisResult>>>,
    cancellations: Option<&DiagnosticReadCancellations>,
) -> ControlFlow<bool, Option<Arc<tcl_lsp_db::CompilerDiagnostics>>> {
    let analysis = if ctx.file.is_some() {
        None
    } else {
        match base.await {
            ControlFlow::Continue(analysis) => Some(analysis),
            ControlFlow::Break(settled) => return ControlFlow::Break(settled),
        }
    };
    match read_compiler_diagnostics(
        ctx,
        registry,
        generic_variable_patterns,
        analysis.as_ref(),
        cancellations,
        report_overlay_miss,
    )
    .await
    {
        Ok(diagnostics) => ControlFlow::Continue(diagnostics),
        Err(DiagnosticReadFailure::Cancelled) => ControlFlow::Break(false),
        Err(DiagnosticReadFailure::Worker(error)) => {
            eprintln!(
                "tcl-lsp: compiler-check worker panicked for {} (is_panic={}); \
                 skipping this document's diagnostics to avoid a retry livelock",
                ctx.uri.as_str(),
                error.is_panic(),
            );
            ControlFlow::Break(true)
        }
    }
}

#[cfg(test)]
#[path = "../tests/diagnostics/analysis_passes.rs"]
mod tests;
