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

//! One document's findings under one policy — the function every surface
//! calls — and the rewrite loop that applies only what that policy shows.
//!
//! `docs/design/compiler/diagnostic-policy.md` § Adapters: an adapter reads
//! one [`Report`] and renders it, and none of them decides anything. The
//! producers a surface runs itself — the analyser, the compiler checks, the
//! optimiser, the XC walk, the BIG-IP model — arrive here already converted
//! to [`Finding`]s; the producers this crate owns — the source-style pass,
//! the byte-integrity pass and the `SslicTcl` projection — run here, so no
//! surface can forget one of them. What comes back is the report: every
//! finding, shown or suppressed, with its reason.
//!
//! The O111 brace-expression hint is a producer over the analyser's W100
//! findings, [`brace_expr_hints`]: a surface adds its findings right after
//! the analyser's, and the policy step decides W100 and O111 each on its own.
//!
//! A surface without the salsa database — `tcl diag`, the MCP tools — runs
//! the analyser, the O111 producer and the compiler checks through
//! [`standalone_findings`], so those surfaces run one producer set rather
//! than each assembling its own.

use std::collections::BTreeSet;
use std::sync::Arc;
use tcl_registry::facts::FactView;

use tcl_compiler::analyser::{Analyser, AnalysisResult, bidi_control_diagnostics};
use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
use tcl_compiler::compiler_checks::run_all_checks;
use tcl_compiler::optimiser::{
    Optimisation, optimise_source_multipass_admitting_standalone_at,
    optimise_source_multipass_admitting_with_analysis_input, optimise_unit,
};
use tcl_compiler::unit_scope::CallSiteEvidence;
use tcl_core_types::{DiagCode, Severity};
use tcl_dialect::DialectProfile;
use tcl_lexer::{LexerConfig, LineIndex};
use tcl_model::diagnostic::{Diagnostic, Producer};
use tcl_source_store::source_decode::DecodeReport;

use crate::diagnostic_policy::{Directives, Finding, Overlap, Policy, Report, apply};
use crate::source_style::{DEFAULT_LINE_ENDING, encoding_integrity_diagnostics, style_diagnostics};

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

/// One document as a surface without the salsa database analyses it.
#[derive(Debug, Clone, Copy)]
pub struct StandaloneDocument<'a> {
    /// The analysis form of the text (lone `\r` rewritten).
    pub source: &'a str,
    /// The document's path, for the analyser's file-scoped facts.
    pub file_path: Option<&'a str>,
    /// The document's dialect.
    pub dialect: &'static DialectProfile,
    /// The registry the surface resolved for the dialect.
    pub registry: FactView<'a>,
    /// `Analyser::with_pack_overlay`'s key.
    pub pack_overlay: u64,
    /// Cross-file call-site evidence, when the surface gathered any.
    pub external_call_sites: Option<&'a CallSiteEvidence>,
    /// The script encoding the text was decoded with
    /// ([`DecodeReport::encoding`](tcl_source_store::source_decode::DecodeReport)).
    pub script_encoding: tcl_cmd_core::encoding::ScriptEncoding,
}

/// What [`standalone_findings`] produced.
#[derive(Debug)]
pub struct StandaloneFindings {
    /// The analysis, whose directive map feeds the policy.
    pub analysis: AnalysisResult,
    /// The analyser's findings, the O111 hints over them
    /// ([`brace_expr_hints`]), then the compiler checks', converted.
    pub produced: Vec<Finding>,
    /// The actual unit shared by these producers; absence is terminal.
    unit: Option<Arc<CompilationUnit>>,
}

impl StandaloneFindings {
    /// Single-pass optimisation candidates from the unit that produced this
    /// document analysis. Source, complete input, grammar and command-store
    /// currency must still match; refusal returns no candidates. This does
    /// not rebuild from a dialect label or grant rewrite/execution authority.
    #[must_use]
    pub fn optimisation_candidates(&self, source: &str) -> Vec<Optimisation> {
        let Some(current) =
            crate::original_context::CurrentSourceContext::capture(source, &self.analysis)
        else {
            return Vec::new();
        };
        let Some(unit) = &self.unit else {
            return Vec::new();
        };
        let Some(input) = self.analysis.resolved_input.as_ref() else {
            return Vec::new();
        };
        let module = &unit.ir_module;
        if unit.source != source
            || module.source != tcl_lexer::SourceImage::document(source)
            || module.lexer_config != current.config()
            || module.dialect_profile != Some(input.unit_profile())
            || module.source_metadata_input.as_ref() != Some(input)
            || module.registry_snapshot.as_ref() != Some(&current.registry().snapshot())
        {
            return Vec::new();
        }
        // Enrich the retained source unit, preserving its independent entry
        // and original metadata. No source re-lowering occurs here.
        let unit = unit
            .as_ref()
            .clone()
            .with_interprocedural(current.registry(), Some(input.unit_profile()));
        optimise_unit(&unit, current.registry(), Some(input.unit_profile()))
    }
}

/// The analyser under `skip` — the policy's production skip — the O111
/// producer over its findings, and the compiler checks, over one
/// compilation unit.
///
/// The producers a surface without the salsa database runs itself, once,
/// so `tcl diag` and the MCP diagnostics tools run the same ones. It reads
/// no policy (rule 2 of `docs/design/compiler/diagnostic-policy.md`): the
/// skip is a producer input, as the analyser takes it, and the caller hands
/// the findings to [`document_report`] and declares the skip there
/// ([`Report::declare_analyser_skip`]).
///
/// One unit serves both producers, built with the document's own
/// environment grammar, the caller's cross-file evidence and the document's
/// stub declarations: the analyser's CFG/SSA tail would otherwise build its
/// own unit without the evidence, and its constant-branch findings (I230,
/// I231) would disagree with the checks'. A stubbed command's argument roles
/// reach both producers for the same reason.
#[must_use]
pub fn standalone_findings(
    doc: &StandaloneDocument<'_>,
    skip: &BTreeSet<DiagCode>,
) -> StandaloneFindings {
    let environment = tcl_registry::model::resolve_environment(doc.dialect.name);
    let context = match environment.context_registry(
        &tcl_registry::model::KeyedVersions::default(),
        doc.pack_overlay,
    ) {
        Ok(context) => context.with_command_store(doc.registry.snapshot().shared_registry()),
        Err(miss) => {
            let mut analysis = AnalysisResult::default();
            analysis.analysis_context_unavailable = Some(miss);
            return StandaloneFindings {
                analysis,
                produced: Vec::new(),
                unit: None,
            };
        }
    };
    let declared = tcl_compiler::analyser::utils::document_declared_surface(
        doc.source,
        doc.file_path,
        doc.dialect.name,
    );
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        doc.dialect,
        doc.dialect,
        Arc::new(context),
        LexerConfig::for_file_grammar(doc.dialect.grammar),
    )
    .with_script_encoding(doc.script_encoding);
    let mut analyser =
        Analyser::with_disabled_diagnostics(skip.iter().map(ToString::to_string).collect())
            .with_file_path(doc.file_path.map(str::to_owned))
            .with_pack_overlay(doc.pack_overlay)
            .with_script_encoding(doc.script_encoding)
            .with_resolved_input(input.clone());
    let settings = analyser.source_compilation_settings();
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry::for_supplied_source(
        doc.registry,
        &input,
        input.lexer_config(),
        Some(input.unit_profile()),
    );
    let unit = Arc::new(
        CompilationUnit::build_with_analysis_input_and_source_settings(
            doc.source,
            UnitBuildOptions {
                registry: doc.registry,
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(input.unit_profile()),
                external_call_sites: doc.external_call_sites,
                declared_commands: Some(&declared),
            },
            Some(&entry),
            &input,
            &settings,
        ),
    );
    analyser.set_cu_override(Arc::clone(&unit));
    let analysis = analyser.analyse(doc.source, doc.dialect.name);
    let mut produced: Vec<Finding> = analysis
        .diagnostics
        .iter()
        .cloned()
        .map(Finding::from)
        .collect();
    let hints = brace_expr_hints(&produced);
    produced.extend(hints);
    produced.extend(
        run_all_checks(unit.as_ref(), doc.registry, Some(doc.dialect))
            .into_iter()
            .map(Finding::from),
    );
    StandaloneFindings {
        analysis,
        produced,
        unit: Some(unit),
    }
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
                .ends_with(tcl_compiler::analyser::diagnostics::W100_HEXADECIMAL_ADVICE)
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

/// What [`optimise_under_policy`] produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimisedSource {
    /// The rewritten text.
    pub text: String,
    /// The rewrites applied, every pass in order — the shown findings'
    /// records, so a rewrite whose finding was suppressed is not here.
    pub applied: Vec<Optimisation>,
    /// One per pass attempted, including the final pass that found nothing.
    pub iterations: usize,
}

/// Iteratively optimise `source` until a fixpoint or `max_iterations` is
/// reached, applying on every pass only the rewrites `policy` shows — and a
/// grouped rewrite only with every member of its group.
///
/// The optimiser's rewrites are findings like any other: a `# noqa` on the
/// command, a file-wide `# tcl-lsp: disable=*`, a code the profile or a
/// configuration layer turned off — each means to a rewrite what it means to
/// a squiggle. The directives are the analyser's own map over the current
/// text, read afresh on every pass: an applied rewrite moves the lines the
/// next pass's directives attach to, and the analyser attributes a `# noqa`
/// to every line of the command it precedes, which is what the editor's
/// squiggles are decided under (#2119). A single-pass profile is
/// `max_iterations == 1`.
///
/// This explicit standalone facade serves `tcl opt` and the MCP `optimize`
/// tool. Current document callers use [`optimise_under_policy_from_analysis`].
/// The loop is the optimiser's ([`optimise_source_multipass_admitting_standalone_at`]), which re-runs the
/// optimiser over each pass's text; this function is what it admits on a
/// pass, so the multipass loop has one owner.
#[must_use]
pub fn optimise_under_policy(
    source: &str,
    registry: FactView<'_>,
    input: Option<&tcl_model::input::ResolvedAnalysisInput>,
    max_iterations: usize,
    policy: &Policy,
) -> OptimisedSource {
    optimise_under_policy_at(source, None, (registry, input), max_iterations, policy)
}

/// [`optimise_under_policy`] for the file at `file_path`: its stub sidecar
/// declares commands for the optimiser as it does for `tcl diag` (#2366).
#[must_use]
pub fn optimise_under_policy_at(
    source: &str,
    file_path: Option<&str>,
    (registry, input): (
        FactView<'_>,
        Option<&tcl_model::input::ResolvedAnalysisInput>,
    ),
    max_iterations: usize,
    policy: &Policy,
) -> OptimisedSource {
    let Some(input) = input.filter(|input| {
        tcl_compiler::registry_invocation::InvocationMetadataContext::for_source_input(
            registry,
            input,
            input.lexer_config(),
            Some(input.unit_profile()),
        )
        .is_some()
    }) else {
        return OptimisedSource {
            text: source.to_owned(),
            applied: Vec::new(),
            iterations: 0,
        };
    };
    let (text, applied, iterations) = optimise_source_multipass_admitting_standalone_at(
        source,
        file_path,
        (registry, Some(input)),
        max_iterations,
        |current, candidates| {
            let current_analysis = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(current, input.analyser_profile().name);
            let mut pass_policy = policy.clone();
            pass_policy.directives = Directives::from_analysis(&current_analysis, current);
            let report = apply(
                candidates.iter().cloned().map(Finding::from).collect(),
                &pass_policy,
            );
            // A group applies whole or not at all: a directive over one
            // member of an O127 pair keeps the other off too (#2149).
            report.applicable_items(candidates)
        },
    );
    OptimisedSource {
        text,
        applied,
        iterations,
    }
}

/// Apply policy to rewrites over a current document's complete input. The
/// input remains fixed while each changed text is analysed and lowered anew.
/// Unavailable, missing, stale or foreign source ownership returns unchanged.
#[must_use]
pub fn optimise_under_policy_from_analysis(
    source: &str,
    registry: FactView<'_>,
    analysis: &AnalysisResult,
    max_iterations: usize,
    policy: &Policy,
) -> OptimisedSource {
    let Some(input) =
        tcl_compiler::source_graph::current_analysis(source, analysis).and_then(|(_, config)| {
            analysis.resolved_input.as_ref().filter(|input| {
                tcl_compiler::registry_invocation::InvocationMetadataContext::for_source_input(
                    registry,
                    input,
                    config,
                    analysis.resolved_profile(),
                )
                .is_some()
            })
        })
    else {
        return OptimisedSource {
            text: source.to_owned(),
            applied: Vec::new(),
            iterations: 0,
        };
    };
    let (text, applied, iterations) = optimise_source_multipass_admitting_with_analysis_input(
        source,
        registry,
        Some(input),
        max_iterations,
        |current, candidates| {
            let current_analysis = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(current, input.analyser_profile().name);
            let mut pass_policy = policy.clone();
            pass_policy.directives = Directives::from_analysis(&current_analysis, current);
            apply(
                candidates.iter().cloned().map(Finding::from).collect(),
                &pass_policy,
            )
            .applicable_items(candidates)
        },
    );
    OptimisedSource {
        text,
        applied,
        iterations,
    }
}
