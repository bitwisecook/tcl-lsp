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

//! Code action source admission, reports and publication.

use super::diagnostics::{published_findings, published_report};
use super::documents::DocumentSourceResult;
use super::semantic_tokens::core_semantic_range;
use super::{Backend, DocumentState, readonly_reference_reports};
use std::collections::HashSet;
use std::ops::ControlFlow;
use std::sync::Arc;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_diagnostics::{diagnostic_policy as core_policy, diagnostic_report as core_report};
use tcl_lsp_diagnostics::policy_layers::PolicyLayers;
use tcl_lsp_navigation::code_actions::{
    CodeActionPlanInputs, lift_bigip_code_actions, lift_context_diagnostics, plan_code_actions,
};
use tcl_lsp_session::positions::range_within_lines;
use tcl_registry::CommandRegistry;
use tower_lsp_server::jsonrpc;
use tower_lsp_server::ls_types::{CodeActionOrCommand, CodeActionParams, Range, Uri};

mod compiler_checks;
mod requests;

pub(super) use compiler_checks::RecentCompilerChecks;

/// [`code_action_report`]'s inputs beyond the document and its analysis,
/// grouped so the call site does not spell out seven parameters.
pub(super) struct CodeActionReportInputs {
    pub(super) published: Vec<tcl_diagnostics::analyser::Diagnostic>,
    pub(super) registry: Arc<CommandRegistry>,
    pub(super) generic_patterns: Option<Vec<String>>,
    pub(super) evidence: Option<Arc<tcl_unit::unit_scope::CallSiteEvidence>>,
    pub(super) recent_checks: Arc<RecentCompilerChecks>,
    pub(super) layers: PolicyLayers,
    pub(super) style_line_length: u32,
    pub(super) xc_for_irules: bool,
}

/// The report the lightbulb reads (`docs/design/compiler/diagnostic-policy.md`
/// § Adapters, code actions): `published_findings` over the uncached
/// compiler checks and the document's own producers (the style pass, the
/// `SslicTcl` projection, O111, the XC findings), through `published_report`
/// — the pull path's own shape, so a fix is decided against the exact set
/// the document publishes.
///
/// The checks retain this analysis's complete input and the project's
/// independent call-site evidence. Missing or stale supplied ownership withholds
/// compiler suggestions while the existing analyser findings remain available.
pub(super) fn code_action_report(
    doc: &DocumentState,
    analysis: &Arc<AnalysisResult>,
    inputs: &CodeActionReportInputs,
) -> core_policy::Report {
    let checks = inputs.recent_checks.for_analysis(
        &doc.text,
        inputs.registry.facts(),
        analysis,
        inputs.generic_patterns.as_ref(),
        inputs.evidence.as_ref(),
    );
    let produced = published_findings(
        &inputs.published,
        &checks,
        inputs.xc_for_irules.then_some(analysis.as_ref()),
        &doc.text,
    );
    // `doc.text` is already this snapshot's analysis form
    // (`DocumentState::normalised_for_analysis`); `doc.raw()` is the
    // client's exact buffer, kept aside for a lone-`\r` document.
    let source_doc = core_report::DocumentSource {
        text: doc.raw(),
        analysis_text: &doc.text,
        decode: doc.decode_report.as_ref(),
        dialect: tcl_registry::model::ingress::profile_for_dialect(&doc.dialect),
        pass: core_report::SourcePass::Tcl {
            line_length: inputs.style_line_length as usize,
        },
    };
    published_report(
        &source_doc,
        produced,
        &inputs.layers,
        core_policy::Directives::from_analysis(analysis, &doc.text),
        Some(analysis),
    )
}

impl Backend {
    async fn code_action_source_for_range(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        range: Range,
    ) -> DocumentSourceResult<
        ControlFlow<(), Option<readonly_reference_reports::OriginalCodeActionSource>>,
    > {
        if doc.dialect == "f5-bigip" {
            return Ok(ControlFlow::Continue(None));
        }
        let Some(source) = self.capture_code_action_source(uri, doc).await? else {
            return Ok(ControlFlow::Break(()));
        };
        if !source.contains_range(range) {
            return Ok(ControlFlow::Break(()));
        }
        Ok(ControlFlow::Continue(Some(source)))
    }

    async fn analysis_for_code_action_source(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        source: Option<&readonly_reference_reports::OriginalCodeActionSource>,
    ) -> DocumentSourceResult<Arc<AnalysisResult>> {
        match source {
            Some(source) => Ok(source.analysis()),
            None => {
                self.analysis_for(uri, doc.text.clone(), doc.dialect.clone())
                    .await
            }
        }
    }

    async fn code_action_published_diagnostics(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &Arc<AnalysisResult>,
        disabled_codes: &HashSet<String>,
    ) -> Vec<tcl_diagnostics::analyser::Diagnostic> {
        self.published_analyser_diagnostics(
            uri,
            &doc.text,
            analysis,
            tcl_registry::model::ingress::profile_for_dialect(&doc.dialect),
            disabled_codes,
        )
        .await
    }
}

impl Backend {
    pub(super) async fn code_action_attempt(
        &self,
        uri: &Uri,
        params: &CodeActionParams,
    ) -> jsonrpc::Result<ControlFlow<Option<Vec<CodeActionOrCommand>>>> {
        let Some(doc) = self.read_document(uri).await? else {
            return Ok(ControlFlow::Break(None));
        };
        let requested = range_within_lines(&doc.text, params.range);
        let range = core_semantic_range(requested);
        // The dedicated BIG-IP adapter retains its existing routing. Ordinary
        // source edits require an actual open, versioned document receipt.
        let ControlFlow::Continue(source) = self
            .code_action_source_for_range(uri, &doc, requested)
            .await?
        else {
            return Ok(ControlFlow::Break(None));
        };
        let analysis = self
            .analysis_for_code_action_source(uri, &doc, source.as_ref())
            .await?;
        // `S-code-actions-rich`: walks the analyser's
        // diagnostics for fixes whose span overlaps the
        // requested range, plus fuzzy `package require`
        // suggestions for the word at the cursor.  Run on a worker.
        let Some(registry) = analysis
            .resolved_registry()
            .map(|registry| registry.snapshot().shared_registry())
        else {
            return Ok(ControlFlow::Break(None));
        };
        // The resolved per-check disabled set — the same one the diagnostics
        // path resolves for this document (folder overrides included) — so the
        // compiler-checks code-action path does not re-surface a quick-fix for
        // a diagnostic the user disabled.
        let (disabled_codes, ..) = self.resolved_analysis_settings(uri).await;
        // The analyser diagnostics this document actually publishes.  Code
        // actions lift their quick-fixes from this set, never from the
        // analyser's raw one, so a W123 the workspace refinements decided to
        // suppress can never leave a "did you mean…?" rewrite behind
        // when the diagnostic itself is gone. What the document *shows* of
        // it is the policy step's decision, taken below with the compiler
        // checks and the optimiser's rewrites in the same report.
        let published = self
            .code_action_published_diagnostics(uri, &doc, &analysis, &disabled_codes)
            .await;
        // Lift the request-context diagnostics (the editor sends the ones it
        // currently shows) so context-driven quick-fixes — e.g. the iRules
        // taint encode-wrap fixes — can act on them even when the analyser
        // didn't re-emit them.
        let context_diags = lift_context_diagnostics(&params.context.diagnostics);
        let dialect = doc.dialect.clone();
        // IRULE4002 generic-name patterns for the iRules-only compiler-checks
        // code-action lowering below (uncached, off the salsa path).
        let generic_patterns = self.generic_variable_patterns.lock().await.clone();
        // The report the lightbulb reads is built the pull path's way
        // (`published_findings`, `published_report`): the style line length
        // and the XC switch feed the same producers, so a fix is decided
        // against the exact set the document publishes.
        let xc_for_irules = tcl_registry::model::ingress::profile_for_dialect(&dialect).is_irules()
            && self.xc_diagnostics_enabled(uri).await;
        let policy_layers = self.resolved_policy_layers(uri).await;
        let report_inputs = CodeActionReportInputs {
            published,
            registry: Arc::clone(&registry),
            generic_patterns,
            evidence: self.session.database.cross_file_evidence_for(uri).await,
            recent_checks: Arc::clone(&self.code_action_checks),
            layers: policy_layers,
            style_line_length: self.resolved_style_line_length(uri).await,
            xc_for_irules,
        };
        // The action builders compose their inserted text with plain `\n`;
        // this is the line ending it is retargeted onto below, so a docstring
        // / `package require` / `# noqa` / extracted `set` inserted into a
        // CRLF or old-Mac document keeps that document's terminators.
        let line_ending = self.resolved_edit_line_ending(uri, doc.raw()).await;
        // The inline-proc refactor substitutes the reached proc's body, so
        // it needs the same export view definition uses.
        let exports = match &source {
            Some(source) => source.exports(),
            None => self.session.workspace.export_snapshot().await,
        };
        // `tclLsp.formatting.docstringStyle` — resolved the same way
        // as every other folder-overridable formatting setting, then handed
        // to the docstring source action so it actually governs where (or
        // whether) a generated stub is inserted.
        let docstring_style = self.resolved_docstring_style(uri).await;
        let uri_key = uri.as_str().to_owned();
        let mut actions = crate::rt::spawn_blocking(move || {
            let report = code_action_report(&doc, &analysis, &report_inputs);
            let profile = tcl_registry::model::ingress::profile_for_dialect(&dialect);
            plan_code_actions(&CodeActionPlanInputs {
                source: &doc.text,
                version: doc.version.and_then(|version| u32::try_from(version).ok()),
                analysis: &analysis,
                report: &report,
                range,
                docstring_style,
                facts: registry.facts(),
                program: tcl_ide_names::call_resolution::ProgramExports {
                    uri: &uri_key,
                    oracle: exports.as_ref(),
                },
                context_diagnostics: &context_diags,
                dialect: profile,
                bigip_config: Self::is_bigip_dialect(profile.name),
            })
        })
        .await
        .map_err(|err| jsonrpc::Error {
            code: jsonrpc::ErrorCode::InternalError,
            message: format!("code_action worker panicked: {err}").into(),
            data: None,
        })?;
        if actions.is_empty() {
            return Ok(ControlFlow::Break(None));
        }
        tcl_ide_edit::retarget_newlines(&mut actions, &line_ending);
        let lifted = if let Some(source) = &source {
            match self
                .code_action_response_transaction(source, actions, params.context.only.as_deref())
                .await?
            {
                readonly_reference_reports::ReadonlyTransaction::Published(lifted) => lifted,
                readonly_reference_reports::ReadonlyTransaction::PublishRefused => {
                    return Ok(ControlFlow::Break(None));
                }
                readonly_reference_reports::ReadonlyTransaction::CurrencyRefused => {
                    return Ok(ControlFlow::Continue(()));
                }
            }
        } else {
            lift_bigip_code_actions(actions, uri, params.context.only.as_deref())
        };
        if lifted.is_empty() {
            return Ok(ControlFlow::Break(None));
        }
        Ok(ControlFlow::Break(Some(lifted)))
    }
}
