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

//! Cancellable base, project and compiler diagnostic reads.

use std::sync::Arc;

use tcl_diagnostics::analyser::{AnalysisResult, Diagnostic};
use tcl_lsp_db::{CompilerDiagnostics, Project};
use tcl_registry::{CommandRegistry, model::OverlayMiss};

use crate::diagnostic_read_cancellation::{self, DiagnosticReadCancellations};
use crate::recovery_source::SalsaAnalysisCtx;
use crate::rt;
use crate::tracked_locks::cancellable_catch;

/// A diagnostic read that could not return a result.
#[derive(Debug)]
pub enum DiagnosticReadFailure {
    /// Salsa cancelled the read. The caller can retry on the latest state.
    Cancelled,
    /// The worker failed. The caller can report the failure and settle this pass.
    Worker(rt::JoinError),
}

fn finish_read<T>(
    result: Result<Option<T>, rt::JoinError>,
    cancellations: Option<&DiagnosticReadCancellations>,
) -> Result<T, DiagnosticReadFailure> {
    match result {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(DiagnosticReadFailure::Cancelled),
        Err(error) => {
            diagnostic_read_cancellation::terminal(cancellations);
            Err(DiagnosticReadFailure::Worker(error))
        }
    }
}

/// Analyse a tracked file using a snapshot owned by its worker. Without a
/// tracked input, the caller chooses the untracked analysis route.
pub async fn read_base_analysis(
    ctx: &SalsaAnalysisCtx<'_>,
    cancellations: Option<&DiagnosticReadCancellations>,
) -> Result<Option<Arc<AnalysisResult>>, DiagnosticReadFailure> {
    let Some(file) = ctx.file else {
        return Ok(None);
    };
    let config = ctx.config;
    let snapshot = ctx.db.snapshot("compute_base_analysis").await;
    let worker_cancellations = cancellations.cloned();
    let result = rt::spawn_blocking(move || {
        cancellable_catch(&snapshot, || {
            tcl_lsp_db::file_analysis_incremental(&*snapshot, file, config)
        })
        .inspect_err(|reason| {
            diagnostic_read_cancellation::observe(worker_cancellations.as_ref(), reason);
        })
        .ok()
    })
    .await;
    finish_read(result, cancellations).map(Some)
}

/// Read opt-in cross-file callback diagnostics, reusing the memoised per-file
/// analysis. Without both tracked inputs, the caller uses the per-file result.
pub async fn read_project_diagnostics(
    ctx: &SalsaAnalysisCtx<'_>,
    project: Option<Project>,
    cancellations: Option<&DiagnosticReadCancellations>,
) -> Result<Option<Vec<Diagnostic>>, DiagnosticReadFailure> {
    let (Some(project), Some(file)) = (project, ctx.file) else {
        return Ok(None);
    };
    let config = ctx.config;
    let snapshot = ctx.db.snapshot("compute_project_diags").await;
    let worker_cancellations = cancellations.cloned();
    let result = rt::spawn_blocking(move || {
        cancellable_catch(&snapshot, || {
            (*tcl_lsp_db::project_callback_diagnostics_for_inputs(
                &*snapshot, file, config, project,
            ))
            .clone()
        })
        .inspect_err(|reason| {
            diagnostic_read_cancellation::observe(worker_cancellations.as_ref(), reason);
        })
        .ok()
    })
    .await;
    finish_read(result, cancellations).map(Some)
}

/// An empty display fallback with no completed compiler or taint analysis.
#[must_use]
pub fn unavailable_compiler_diagnostics() -> Arc<CompilerDiagnostics> {
    Arc::new(CompilerDiagnostics {
        checks: Vec::new(),
        optimisations: Vec::new(),
        taint_replays: tcl_compiler::taint::TaintReplayAnalysis::unavailable(),
    })
}

/// Read tracked compiler diagnostics, or run the cold check on the supplied
/// base analysis for an untracked source. A tracked read can return `Ok(None)`
/// when its compiler inputs are unavailable. The tracked worker reports
/// recorded overlay misses before releasing its snapshot, even on cancellation.
pub async fn read_compiler_diagnostics(
    ctx: &SalsaAnalysisCtx<'_>,
    registry: &Arc<CommandRegistry>,
    generic_variable_patterns: Option<&[String]>,
    analysis: Option<&Arc<AnalysisResult>>,
    cancellations: Option<&DiagnosticReadCancellations>,
    report_overlay_miss: fn(&OverlayMiss),
) -> Result<Option<Arc<CompilerDiagnostics>>, DiagnosticReadFailure> {
    if let Some(file) = ctx.file {
        let config = ctx.config;
        let snapshot = ctx.db.snapshot("compute_compiler_diags").await;
        let worker_cancellations = cancellations.cloned();
        let result = rt::spawn_blocking(move || {
            let diagnostics = cancellable_catch(&snapshot, || {
                tcl_lsp_db::compiler_check_diagnostics_if_available(&*snapshot, file, config)
            })
            .inspect_err(|reason| {
                diagnostic_read_cancellation::observe(worker_cancellations.as_ref(), reason);
            })
            .ok();
            for miss in tcl_lsp_db::take_overlay_misses() {
                report_overlay_miss(&miss);
            }
            diagnostics
        })
        .await;
        return finish_read(result, cancellations);
    }

    let Some(analysis) = analysis.cloned() else {
        return Ok(Some(unavailable_compiler_diagnostics()));
    };
    let text = ctx.text.to_owned();
    let registry = Arc::clone(registry);
    let generic_variable_patterns = generic_variable_patterns.map(<[String]>::to_vec);
    let diagnostics = rt::spawn_blocking(move || {
        Arc::new(
            tcl_lsp_db::compiler_check_diagnostics_uncached_from_analysis(
                &text,
                registry.facts(),
                &analysis,
                generic_variable_patterns.as_deref(),
                // No SourceFile means no stored cross-file evidence.
                None,
            ),
        )
    })
    .await
    .unwrap_or_else(|_| unavailable_compiler_diagnostics());
    Ok(Some(diagnostics))
}
