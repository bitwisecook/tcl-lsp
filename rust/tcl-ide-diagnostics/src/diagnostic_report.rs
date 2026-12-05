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

//! Apply diagnostic policy to the findings and source passes of one document.

use tcl_compiler::optimiser::Optimisation;
use tcl_core_types::{DiagCode, Severity};
use tcl_diagnostics::analyser::{AnalysisResult, bidi_control_diagnostics};
use tcl_dialect::DialectProfile;
use tcl_lexer::LineIndex;
use tcl_model::diagnostic::{Diagnostic, Producer};
use tcl_source_store::source_decode::DecodeReport;

use crate::diagnostic_policy::{Directives, Finding, Overlap, Policy, Report, apply};
use crate::source_style::{DEFAULT_LINE_ENDING, encoding_integrity_diagnostics, style_diagnostics};

/// Keep the rewrites shown by the policy for this pass, admitting a grouped
/// rewrite only when every member is shown.
#[must_use]
pub fn admit_optimisations(
    candidates: Vec<Optimisation>,
    policy: &Policy,
    directives: Directives,
) -> Vec<Optimisation> {
    let mut pass_policy = policy.clone();
    pass_policy.directives = directives;
    apply(
        candidates.iter().cloned().map(Finding::from).collect(),
        &pass_policy,
    )
    .applicable_items(candidates)
}

/// Which source-text producers run for a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourcePass {
    /// A Tcl document: the style pass (W111 line length, W112 trailing
    /// whitespace, W115 comment continuation, W118 line endings) with the
    /// byte-integrity checks (W107, W109). `line_length` is the W111
    /// threshold.
    Tcl {
        /// `tclLsp.style.lineLength`.
        line_length: usize,
    },
    /// A non-Tcl F5 model document (BIG-IP configuration, iApp APL), which
    /// never runs the Tcl analyser: only the integrity codes and W305, which
    /// apply to every text language. The style lints have separate
    /// syntax-policy questions and stay out.
    IntegrityOnly,
}

/// The document a report is about.
#[derive(Debug, Clone, Copy)]
pub struct DocumentSource<'a> {
    /// The client's exact buffer — what W118 reads, and what every span is
    /// lifted against.
    pub text: &'a str,
    /// The analysis form (a lone `\r` rewritten to `\n`), the same length as
    /// `text`. Source contributors read this form.
    pub analysis_text: &'a str,
    /// The byte decoder's report, when the surface has bytes.
    pub decode: Option<&'a DecodeReport>,
    /// The document's dialect.
    pub dialect: &'static DialectProfile,
    /// Which source-text producers run.
    pub pass: SourcePass,
}

/// A host-registered producer of document findings and diagnostic overlap claims.
pub trait FindingSource: Send + Sync {
    fn findings(&self, document: &DocumentSource<'_>) -> Vec<Finding>;

    fn overlaps(&self, _dialect: &DialectProfile) -> Vec<Overlap> {
        Vec::new()
    }
}

/// The report for one document: `produced` — the findings the surface's own
/// producers emitted, in the order it wants them rendered — plus the
/// source-text producers, under `policy`.
///
/// Every step that hides or relabels a finding happens inside
/// [`apply`]; nothing here filters.
#[must_use]
pub fn document_report(
    doc: &DocumentSource<'_>,
    produced: Vec<Finding>,
    policy: &Policy,
) -> Report {
    document_report_with_analysis(doc, produced, policy, None)
}

/// Report with the actual retained analysis for source/comment ownership.
/// A supplied analysis whose original image is unavailable cannot borrow a
/// profile-default comment world.
#[must_use]
pub fn document_report_with_analysis(
    doc: &DocumentSource<'_>,
    produced: Vec<Finding>,
    policy: &Policy,
    analysis: Option<&AnalysisResult>,
) -> Report {
    document_report_with_sources(doc, produced, policy, analysis, &[])
}

/// Report with document-specific producers registered by the host.
#[must_use]
pub fn document_report_with_sources(
    doc: &DocumentSource<'_>,
    produced: Vec<Finding>,
    policy: &Policy,
    analysis: Option<&AnalysisResult>,
    sources: &[&dyn FindingSource],
) -> Report {
    let mut findings = produced;
    let line_index = LineIndex::new_lsp(doc.text);
    match doc.pass {
        SourcePass::Tcl { line_length } => {
            findings.extend(
                match analysis {
                    Some(analysis) => crate::source_style::style_facts_from_analysis(
                        doc.text,
                        line_length,
                        DEFAULT_LINE_ENDING,
                        doc.decode,
                        analysis,
                    ),
                    None => style_diagnostics(
                        doc.text,
                        line_length,
                        DEFAULT_LINE_ENDING,
                        doc.decode,
                        doc.dialect,
                    ),
                }
                .into_iter()
                .map(|d| Finding::from_style(d, doc.text, &line_index)),
            );
        }
        SourcePass::IntegrityOnly => {
            findings.extend(
                encoding_integrity_diagnostics(doc.text, doc.decode)
                    .into_iter()
                    .map(|d| Finding::from_style(d, doc.text, &line_index)),
            );
            findings.extend(
                bidi_control_diagnostics(doc.text)
                    .into_iter()
                    .map(Finding::from),
            );
        }
    }
    findings.extend(sources.iter().flat_map(|source| source.findings(doc)));
    let mut report = apply(findings, policy);
    if let Some(analysis) = analysis {
        report.retain_analysis_context(analysis);
    }
    report
}

/// The O111 producer over the unbraced-expression fact: one finding at the
/// span of every W100 the analyser emitted, whatever policy later decides
/// for either.
///
/// `docs/design/compiler/diagnostic-policy.md` § What the producers leave to
/// the policy: W100 and O111 consume the same fact, and the policy step
/// decides each on its own — a layer that turns W100 off or a `# noqa: W100`
/// leaves O111 standing, and the optimiser's switch and profile reach O111
/// where they reach every other O-code. It reads no policy. W100 is a fact code
/// ([`crate::diagnostic_policy::FACT_CODES`]), so no layer's skip takes the
/// input away; a `# tcl-lsp: disable=W100` still does, because the analyser
/// folds the file directive into its own skip.
#[must_use]
pub fn brace_expr_hints(produced: &[Finding]) -> Vec<Finding> {
    produced
        .iter()
        .filter(|f| f.producer == Producer::Analyser && f.code == DiagCode::W100)
        .map(|w100| {
            let message = if w100
                .message
                .ends_with(tcl_diagnostics::analyser::diagnostics::W100_HEXADECIMAL_ADVICE)
            {
                HEXADECIMAL_CONVERSION_HINT
            } else {
                BRACE_EXPR_HINT
            };
            Finding {
                diagnostic: Diagnostic::new(
                    Producer::Optimiser,
                    DiagCode::O111,
                    w100.span,
                    message,
                    Severity::Info,
                ),
                data: None,
            }
        })
        .collect()
}

/// The O111 message.
const BRACE_EXPR_HINT: &str = "Brace expression text (for example, `expr {...}` / `if {...}`) to pass \
                               a single static argument, enabling bytecode compilation and avoiding \
                               per-evaluation substitution/parsing overhead.";

/// The O111 message for a hexadecimal conversion W100 cannot brace.
const HEXADECIMAL_CONVERSION_HINT: &str = "Consider using scan with %x for hexadecimal conversion. \
                                           Direct bracing changes the expression's syntax.";
