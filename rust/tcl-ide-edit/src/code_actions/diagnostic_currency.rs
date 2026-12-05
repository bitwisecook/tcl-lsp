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

//! Current source correspondence for diagnostic edits, independently of meaning.

use tcl_diagnostics::analyser::{AnalysisResult, Diagnostic};
use tcl_diagnostics::compiler_checks::Diagnostic as CompilerDiagnostic;
use tcl_lexer::{SourceImage, Span};

use tcl_ide_model::original_context::WorkspaceDiagnosticSourceContext;

/// A borrowed current document and its actual retained analysis inputs.
/// Source currency grants no Native handler, name, value, evaluation,
/// equivalence or editing permission; a fix still comes from its own issuer.
pub struct DiagnosticEditSource<'a> {
    source: &'a str,
    analysis: &'a AnalysisResult,
    context: WorkspaceDiagnosticSourceContext,
    registry: tcl_registry::RegistrySemanticKey,
}

impl<'a> DiagnosticEditSource<'a> {
    /// Capture exact current Document bytes, complete config and Registry.
    /// Existing analysis is required; no profile label reconstructs its owner.
    #[must_use]
    pub fn for_analysis(source: &'a str, analysis: &'a AnalysisResult) -> Option<Self> {
        // Implementation contract: naming.editor.original-diagnostic-edit-currency
        // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
        if analysis.analysis_context_unavailable.is_some() {
            return None;
        }
        let context = WorkspaceDiagnosticSourceContext::for_analysis(analysis)?;
        let input = analysis.resolved_input.as_ref()?;
        if context.image() != &SourceImage::document(source)
            || context.config() != input.lexer_config()
        {
            return None;
        }
        let registry = analysis.resolved_registry()?.snapshot().semantic_key();
        Some(Self {
            source,
            analysis,
            context,
            registry,
        })
    }

    /// Exact document text authenticated by the retained source owner.
    #[must_use]
    pub const fn source(&self) -> &'a str {
        self.source
    }

    /// A complete valid UTF-8 source extent, including end-of-file insertions.
    #[must_use]
    pub fn contains_span(&self, span: Span) -> bool {
        self.source.get(span.as_range()).is_some()
    }

    /// Report conversion preserves the original issuer and its current source.
    #[must_use]
    pub fn matches_finding(
        &self,
        finding: &tcl_ide_diagnostics::diagnostic_policy::Finding,
    ) -> bool {
        if let Some(original) = finding.original_analyser_diagnostic() {
            return self.matches_analyser_diagnostic(original);
        }
        if let Some(original) = finding.original_compiler_diagnostic() {
            return self.matches_compiler_diagnostic(original);
        }
        matches!(
            finding.producer,
            tcl_model::diagnostic::Producer::SourceStyle
        ) && self.contains_span(finding.span)
    }

    /// Exact worker-issued rewrite group and original source inputs. Policy
    /// visibility is checked separately by `Report::applicable_rewrites`.
    #[must_use]
    pub fn matches_optimiser_rewrite_group(
        &self,
        members: &[&tcl_ide_diagnostics::diagnostic_policy::Finding],
    ) -> bool {
        let Some(originals) = members
            .iter()
            .map(|finding| finding.original_optimiser_rewrite())
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        if !tcl_compiler::optimiser::Optimisation::is_original_rewrite_group(&originals) {
            return false;
        }
        members.iter().zip(&originals).all(|(finding, original)| {
            let Some(issuer) = original.original_rewrite_batch() else {
                return false;
            };
            finding.producer == tcl_model::diagnostic::Producer::Optimiser
                && finding.code == original.code
                && finding.span == original.span
                && finding.fixes.is_empty()
                && self.contains_span(original.span)
                && self
                    .analysis
                    .retained_command_realm()
                    .is_some_and(|realm| issuer.matches_source_realm(realm))
                && self
                    .analysis
                    .matches_optimiser_source_origin(issuer.source_origin())
                && issuer.image() == self.context.image()
                && issuer.analysis_input().lexer_config() == self.context.config()
                && issuer.registry().semantic_key() == self.registry
                && self.analysis.resolved_input.as_ref() == Some(issuer.analysis_input())
        })
    }

    /// A published fix must occur independently in the current analyser set.
    /// Diagnostic titles and messages are presentation and may differ.
    #[must_use]
    pub fn matches_analyser_diagnostic(&self, diagnostic: &Diagnostic) -> bool {
        self.contains_span(diagnostic.span)
            && self.analysis.diagnostics.iter().any(|current| {
                current.code == diagnostic.code
                    && current.span == diagnostic.span
                    && diagnostic
                        .fixes
                        .iter()
                        .all(|fix| current.fixes.contains(fix))
            })
    }

    /// Compare the check issuer's independent whole-source/config/Registry.
    /// Missing or foreign provenance cannot issue a fix or suppression edit.
    #[must_use]
    pub fn matches_compiler_diagnostic(&self, diagnostic: &CompilerDiagnostic) -> bool {
        let Some(issuer) = diagnostic.evidence.source_context.as_ref() else {
            return false;
        };
        self.contains_span(diagnostic.span)
            && issuer.image() == self.context.image()
            && issuer.lexer_config() == self.context.config()
            && issuer.registry().semantic_key() == self.registry
            && self.analysis.resolved_input.as_ref() == Some(issuer.analysis_input())
    }
}
