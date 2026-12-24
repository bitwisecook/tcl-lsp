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

//! Tcl diagnostics assembly, LSP presentation and ordered delivery.

#![forbid(unsafe_code)]

pub mod admission;
pub mod closed_badges;
pub mod command_refinement;
pub mod pack_notices;
pub mod package_refinement;
pub mod policy_layers;
pub mod publisher;
pub mod pull;
mod rewrite_payload;
pub mod scheduling;
pub mod workspace_diagnostic_sources;

use serde::Serialize;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_diagnostics::{diagnostic_policy as core_policy, diagnostic_report as core_report};
use tcl_lsp_session::diagnostic_read_cancellation::{DiagnosticReadCancellations, terminal};
use tcl_lsp_session::positions::lift_span;

/// The reason a diagnostic pass could not publish a current report.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DiagnosticUnavailable {
    /// The current source or its analysis is still pending.
    Pending,
    /// The retained input or result no longer matches the current source.
    Stale,
    /// Required source or analysis context is unavailable.
    Context,
    /// A diagnostic provider or its worker failed.
    ProviderError,
    /// The diagnostic read was cancelled.
    Cancelled,
    /// This source does not support the requested diagnostic operation.
    Unsupported,
    /// The request requires an open document.
    NotOpen,
}

/// Record unavailable provider context as a terminal diagnostic read outcome.
pub fn terminal_if_context(
    scope: Option<&DiagnosticReadCancellations>,
    completion: Result<(), DiagnosticUnavailable>,
) {
    if matches!(completion, Err(DiagnosticUnavailable::Context)) {
        terminal(scope);
    }
}

/// Run the report producers and record the analyser's skip when it ran.
#[must_use]
pub fn published_report(
    doc: &core_report::DocumentSource<'_>,
    produced: Vec<core_policy::Finding>,
    policy: &core_policy::Policy,
    analysis: Option<&AnalysisResult>,
) -> core_policy::Report {
    let mut report = core_report::document_report_with_sources(
        doc,
        produced,
        policy,
        analysis,
        tcl_ide_sslictcl::FINDING_SOURCES,
    );
    if analysis.is_some() {
        report.declare_analyser_skip(policy);
    }
    report
}

/// Render shown findings with rewrite data bound to the host's source receipt.
/// The host proves currency before yielding its association. The renderer
/// accepts only whole rewrite groups from the supplied analysis.
#[must_use]
pub fn lift_report_with_rewrites(
    doc: &core_report::DocumentSource<'_>,
    report: &core_policy::Report,
    analysis: Option<&AnalysisResult>,
    association: impl FnOnce(&AnalysisResult) -> Option<serde_json::Value>,
) -> Vec<ls_types::Diagnostic> {
    let payloads = rewrite_payload::original_rewrite_payloads(doc, report, analysis, association);
    lift_report(doc.text, report, |finding| {
        payloads.get(&std::ptr::from_ref(finding)).cloned()
    })
}

/// The wire severity for a shared [`tcl_core_types::Severity`], as every
/// lift publishes it: `Hint` and `Suggestion` both render as `HINT`.
fn lsp_severity(severity: tcl_core_types::Severity) -> ls_types::DiagnosticSeverity {
    use ls_types::DiagnosticSeverity;
    match severity {
        tcl_core_types::Severity::Error => DiagnosticSeverity::ERROR,
        tcl_core_types::Severity::Warning => DiagnosticSeverity::WARNING,
        tcl_core_types::Severity::Info => DiagnosticSeverity::INFORMATION,
        tcl_core_types::Severity::Hint | tcl_core_types::Severity::Suggestion => {
            DiagnosticSeverity::HINT
        }
    }
}

/// Render shown findings and their retained editor payloads as LSP diagnostics.
#[must_use]
pub fn lift_report(
    text: &str,
    report: &core_policy::Report,
    payload: impl Fn(&core_policy::Finding) -> Option<serde_json::Value>,
) -> Vec<ls_types::Diagnostic> {
    use ls_types::{DiagnosticTag, NumberOrString};
    let line_index = tcl_lexer::LineIndex::new_lsp(text);
    let mut diagnostics: Vec<_> = report
        .shown()
        .map(|shown| {
            let finding = shown.finding;
            let data = payload(finding).or_else(|| finding.structured_data());
            ls_types::Diagnostic {
                range: lift_span(text, &line_index, finding.span),
                severity: Some(lsp_severity(shown.severity)),
                code: Some(NumberOrString::String(finding.code.to_string())),
                code_description: finding
                    .reference
                    .as_ref()
                    .and_then(|reference| reference.url.parse().ok())
                    .map(|href| ls_types::CodeDescription { href }),
                source: Some("tcl-lsp".to_string()),
                message: finding.message.clone(),
                related_information: None,
                tags: shown.tag.map(|tag| {
                    vec![match tag {
                        tcl_core_types::DiagTag::Unnecessary => DiagnosticTag::UNNECESSARY,
                        tcl_core_types::DiagTag::Deprecated => DiagnosticTag::DEPRECATED,
                    }]
                }),
                data,
            }
        })
        .collect();
    if let Some(miss) = report.analysis_context_unavailable() {
        diagnostics.push(ls_types::Diagnostic {
            range: ls_types::Range::default(),
            severity: Some(ls_types::DiagnosticSeverity::ERROR),
            code: Some(NumberOrString::String(
                "ANALYSIS_CONTEXT_UNAVAILABLE".to_owned(),
            )),
            source: Some("tcl-lsp".to_owned()),
            message: miss.to_string(),
            data: report.analysis_context_status_data(),
            ..ls_types::Diagnostic::default()
        });
    }
    diagnostics
}

/// The findings of the analyser's own family: `diagnostics` converted, in
/// order — a conversion, nothing more.
#[must_use]
pub fn analyser_findings(
    diagnostics: &[tcl_diagnostics::analyser::Diagnostic],
) -> Vec<core_policy::Finding> {
    diagnostics
        .iter()
        .cloned()
        .map(core_policy::Finding::from)
        .collect()
}

/// The compiler-checks pipeline's findings and the optimiser's, in the
/// order the lifts always published them: checks first, then rewrites.
fn compiler_findings(
    checks: &[tcl_diagnostics::compiler_checks::Diagnostic],
    optimisations: &[tcl_optimiser::Optimisation],
) -> Vec<core_policy::Finding> {
    checks
        .iter()
        .cloned()
        .map(core_policy::Finding::from)
        .chain(
            optimisations
                .iter()
                .cloned()
                .map(core_policy::Finding::from),
        )
        .collect()
}

/// Assemble analyser findings, brace hints, compiler findings and
/// optional findings supplied by the caller's selected domain producer.
#[must_use]
pub fn published_findings(
    analyser_diags: &[tcl_diagnostics::analyser::Diagnostic],
    compiler_checks: &[tcl_diagnostics::compiler_checks::Diagnostic],
    optimisations: &[tcl_optimiser::Optimisation],
    domain_findings: Vec<core_policy::Finding>,
) -> Vec<core_policy::Finding> {
    let mut produced = analyser_findings(analyser_diags);
    let hints = core_report::brace_expr_hints(&produced);
    produced.extend(hints);
    produced.extend(compiler_findings(compiler_checks, optimisations));
    produced.extend(domain_findings);
    produced
}
