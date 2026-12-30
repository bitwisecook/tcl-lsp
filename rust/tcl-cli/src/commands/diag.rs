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

//! Diagnostic verbs: `diag` / `lint` (identical) and `validate`.
//!
//! Drive the analyser in `tcl-unit`. Unlike the transform verbs, these
//! analyse each input document separately (a per-file loop), each under its
//! own policy (`docs/design/compiler/diagnostic-policy.md` § Adapters): the
//! rows are the report's shown findings, and this verb decides nothing.

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;
use tcl_cli_support::baseline::{self, Occurrence};
use tcl_cli_support::diagnostics::{
    StandaloneDocument, StandaloneWorkspace, standalone_findings_in_workspace,
};
use tcl_cli_support::sarif::{self, Location, Region, ResultEntry, ResultFix, Suppression};
use tcl_cli_support::{InputDocument, OutputTarget, registry_for_dialect, write_text_output};
use tcl_diagnostics::analyser::{AnalysisResult, Diagnostic, Severity};
use tcl_ide_diagnostics::diagnostic_policy::{Directives, Policy, PolicyBuilder, Reason, Report};
use tcl_ide_diagnostics::diagnostic_report::{
    DocumentSource, SourcePass, document_report_with_sources,
};
use tcl_ide_diagnostics::source_style::DEFAULT_LINE_LENGTH;
use tcl_lexer::{LineIndex, SourceImage};
use tcl_unit::unit_scope::CallSiteEvidence;

use crate::cli::{DiagArgs, InputArgs, LintFailureThreshold, ReportArgs, ReportFormat};
use crate::commands::diag_workspace::DiagWorkspace;
use crate::commands::policy::{ConfigLayers, invocation_layer};
use crate::parallel::in_parallel;

/// One diagnostic in the `diag` report (fields are emitted in a fixed order).
#[derive(Serialize)]
struct DiagItem {
    line: u32,
    column: u32,
    severity: &'static str,
    code: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
}

/// One `--show-suppressed` entry: a suppressed finding (positioned), a
/// declared gap (`null` position, severity and message — the policy turned
/// the code off before any producer could compute it for this document), or
/// a producer the verb did not run (`producer` and `codes` in place of
/// `code`: one entry per producer and reason, not one per code).
#[derive(Serialize)]
struct SuppressedItem {
    line: Option<u32>,
    column: Option<u32>,
    severity: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    producer: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    codes: Option<Vec<String>>,
    message: Option<String>,
    reason: String,
}

/// Per-file diagnostic report entry.
#[derive(Serialize)]
struct FileReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    analysis_context_unavailable: Option<serde_json::Value>,
    file: String,
    diagnostics: Vec<DiagItem>,
    /// `--show-suppressed`'s rows; absent (and so unserialised) without the
    /// flag, so the plain report is unchanged byte for byte.
    #[serde(skip_serializing_if = "Option::is_none")]
    suppressed: Option<Vec<SuppressedItem>>,
}

/// One error in the `validate` JSON payload (carries its file).
#[derive(Serialize)]
struct ValidateError {
    file: String,
    line: u32,
    column: u32,
    severity: &'static str,
    code: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
}

/// `validate --json` payload.
#[derive(Serialize)]
struct ValidatePayload {
    ok: bool,
    inputs: usize,
    error_count: usize,
    errors: Vec<ValidateError>,
}

/// Map a severity to its lowercase name (`Severity.name.lower()`)
/// vocabulary (`error` / `warning` / `info` / `hint`). The `Suggestion`
/// tier corresponds to the `info` severity.
fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info | Severity::Suggestion => "info",
        Severity::Hint => "hint",
    }
}

fn reaches_failure_threshold(severity: Severity, threshold: LintFailureThreshold) -> bool {
    match threshold {
        LintFailureThreshold::Error => severity == Severity::Error,
        LintFailureThreshold::Warning => matches!(severity, Severity::Error | Severity::Warning),
        LintFailureThreshold::Info => severity != Severity::Hint,
        LintFailureThreshold::Hint => true,
        LintFailureThreshold::None => false,
    }
}

/// Render one diagnostic text line (the
/// inline `diag` format): `label:line:col: severity<7> code<8> message`.
fn format_line(
    file: &str,
    line: u32,
    column: u32,
    severity: &str,
    code: &str,
    message: &str,
) -> String {
    let code = if code.is_empty() { "-" } else { code };
    format!("{file}:{line}:{column}: {severity:<7} {code:<8} {message}")
}

/// Render one suppressed finding's text row, in [`format_line`]'s shape with
/// its reason appended: `{file}:{line}:{column}: hidden<7> code<8> message
/// [reason]`.
fn format_hidden_line(
    file: &str,
    line: u32,
    column: u32,
    code: &str,
    message: &str,
    reason: &str,
) -> String {
    format!(
        "{} [{reason}]",
        format_line(file, line, column, "hidden", code, message)
    )
}

/// Render one declared gap's text row — no position, no message:
/// `{file}: hidden<7> code<8> [reason]`.
fn format_gap_line(file: &str, code: &str, reason: &str) -> String {
    let code = if code.is_empty() { "-" } else { code };
    format!("{file}: {:<7} {code:<8} [{reason}]", "hidden")
}

/// Render one not-run row's text — the producer's sentence and how many of
/// its codes the row explains, in place of a code:
/// `{file}: hidden<7> -<8> optimiser not run on this surface (27 codes) [reason]`.
fn format_not_run_line(file: &str, message: &str, codes: usize, reason: &str) -> String {
    let count = if codes == 1 {
        "1 code".to_owned()
    } else {
        format!("{codes} codes")
    };
    format!(
        "{file}: {:<7} {:<8} {message} ({count}) [{reason}]",
        "hidden", "-"
    )
}

/// One collected diagnostic, pre-resolved to a 1-based line / column.
struct Row {
    region: Region,
    severity: Severity,
    code: String,
    message: String,
    data: Option<serde_json::Value>,
    fixes: Vec<ResultFix>,
}

/// One `--show-suppressed` row: a suppressed finding (positioned, the
/// producer's own severity and message), a declared gap (no position,
/// severity or message), or a producer the verb did not run (no position or
/// severity, the producer's sentence as the message, and its codes).
struct HiddenRow {
    region: Option<Region>,
    /// Whether a comment in the document hides the finding, rather than a
    /// configuration layer.
    in_source: bool,
    severity: Option<Severity>,
    /// The finding's or the gap's code; `None` for a not-run row.
    code: Option<String>,
    /// A not-run row's producer and the codes it explains.
    not_run: Option<(&'static str, Vec<String>)>,
    message: Option<String>,
    reason: String,
}

/// [`collect_rows`]'s result: the shown rows, and — for `--show-suppressed`
/// — the hidden ones. [`run_validate`] reads `shown` only.
struct DocumentRows {
    analysis_context_unavailable: Option<serde_json::Value>,
    shown: Vec<Row>,
    hidden: Vec<HiddenRow>,
}

/// What a run asks of [`collect_rows`] beyond the shown findings.
#[derive(Clone, Copy, Default)]
struct RowOptions {
    ignore_source_suppressions: bool,
    /// Compute the findings a layer or a file directive turns off, so a SARIF
    /// report can carry them as suppressed results.
    include_suppressed_findings: bool,
    include_fixes: bool,
}

impl RowOptions {
    fn for_report(report: &ReportArgs) -> Self {
        let sarif = report.format == Some(ReportFormat::Sarif);
        Self {
            ignore_source_suppressions: report.ignore_source_suppressions,
            include_suppressed_findings: sarif && report.show_suppressed,
            include_fixes: sarif,
        }
    }
}

/// The one-based UTF-16 region of `span`.
fn region_of(span: tcl_lexer::Span, source: &str, line_index: &LineIndex) -> Region {
    let start = line_index.position_at_utf16(span.start(), source);
    let end = line_index.position_at_utf16(span.end(), source);
    Region {
        start_line: start.line + 1,
        start_column: start.character.get() + 1,
        end_line: end.line + 1,
        end_column: end.character.get() + 1,
    }
}

/// Every document's rows, in input order. Each document is analysed on its own,
/// so the machine's processors share the list.
fn collect_document_rows(
    documents: &[InputDocument],
    dialect_override: Option<&'static tcl_dialect::DialectProfile>,
    layers: &ConfigLayers,
    options: RowOptions,
) -> anyhow::Result<Vec<DocumentRows>> {
    let names: Vec<Vec<String>> = if documents.len() < 2 {
        Vec::new()
    } else {
        in_parallel(documents, |document| {
            document_proc_names(document, document.effective_dialect(dialect_override))
        })?
    };
    if let [document] = documents {
        return Ok(vec![collect_rows(
            document,
            document.effective_dialect(dialect_override),
            layers.builder_for(document.path.as_deref()),
            None,
            Surroundings::SourcedFiles,
            options,
        )]);
    }
    let evidence = cross_file_call_site_evidence(documents, dialect_override, &names)?;
    let workspace = diag_workspace(documents, dialect_override);
    let inputs: Vec<_> = documents
        .iter()
        .enumerate()
        .map(|(index, document)| {
            let slice = evidence
                .as_ref()
                .map(|all| all.slice_for(names[index].iter().map(String::as_str)));
            // Reading a project layer may print a warning, so it stays here.
            (
                document,
                layers.builder_for(document.path.as_deref()),
                slice,
                workspace.as_ref().map(|shared| (shared, index)),
            )
        })
        .collect();
    in_parallel(&inputs, |(document, policy, slice, workspace)| {
        collect_rows(
            document,
            document.effective_dialect(dialect_override),
            policy.clone(),
            slice.as_ref(),
            Surroundings::Inputs(*workspace),
            options,
        )
    })
}

/// The other files a document is reported with.
#[derive(Clone, Copy)]
enum Surroundings<'a> {
    /// The inputs of one run, and this document's place among them.
    Inputs(Option<(&'a DiagWorkspace, usize)>),
    /// The only input: the files it names with `source`, if any.
    SourcedFiles,
}

/// Cross-file call-site evidence across every input document, resolved against
/// `names`, the procedures each document declares.
///
/// `tcl diag a.tcl b.tcl` is a multi-file compilation just as much as the
/// editor's workspace is: without this, `a.tcl` would fold a parameter that
/// `b.tcl` calls with a different literal.  `None` for a single input — one
/// file is not a project, and asserting a closed world from it would be
/// wrong.
fn cross_file_call_site_evidence(
    documents: &[InputDocument],
    dialect_override: Option<&'static tcl_dialect::DialectProfile>,
    names: &[Vec<String>],
) -> anyhow::Result<Option<CallSiteEvidence>> {
    if documents.len() < 2 {
        return Ok(None);
    }
    let known: HashSet<String> = names.iter().flatten().cloned().collect();
    // Naming several files on one command line asserts they are one program,
    // so an unenumerable dispatch in any of them may reach any of their
    // procedures.  The editor derives the same bound from the `source` graph
    // (`tcl_db::file_dispatch_reach`); here the user has stated it.
    let mut reach: Vec<String> = known.iter().cloned().collect();
    reach.sort();
    let scans = in_parallel(documents, |document| {
        let dialect = document.effective_dialect(dialect_override);
        let source = document.analysis_source();
        let file_path = document.path.as_deref().map(|p| p.display().to_string());
        // Each file's call sites are read on its *own* command surface: a
        // stub declared there names the callbacks and script bodies this scan
        // must credit, exactly as the catalogue does for a shipped command.
        let declared = tcl_binding::stubs::document_declared_surface(
            &source,
            file_path.as_deref(),
            dialect.name,
        );
        tcl_unit::unit_scope::scan_source_call_sites(
            &source,
            registry_for_dialect(dialect.name).facts(),
            Some(&declared),
            dialect,
            &known,
            &reach,
        )
    })?;
    let mut merged = CallSiteEvidence::default();
    for scan in &scans {
        merged.merge_from(scan);
    }
    Ok(Some(merged))
}

fn diag_workspace(
    documents: &[InputDocument],
    dialect_override: Option<&'static tcl_dialect::DialectProfile>,
) -> Option<DiagWorkspace> {
    let profiles: Vec<_> = documents
        .iter()
        .map(|document| document.effective_dialect(dialect_override))
        .collect();
    DiagWorkspace::build(documents, &profiles)
}

/// The qualified names of every procedure `document` declares, from the same
/// [`tcl_binding::signature_scan`] the analyser and the LSP index use.
/// The fresh complete-document ingress selects the actual file grammar.
fn document_proc_names(
    document: &InputDocument,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<String> {
    tcl_binding::signature_scan::extract_signatures(
        &document.analysis_source(),
        registry_for_dialect(dialect.name).facts(),
    )
    .procedure_declarations
    .into_iter()
    .filter_map(|declaration| declaration.source_spelling())
    .collect()
}

/// Every diagnostic the editor surfaces for one document, as rows: the
/// analyser's syntactic / semantic checks, the compiler-checks pass (shimmer
/// `S1xx`, taint `T1xx` / `W2xx`, iRules data-flow) and — the report's own —
/// the source-text pass (`W111` line length, `W112` trailing whitespace,
/// `W115` comment continuation, `W118` line endings, plus the byte-backed
/// `W107` / `W109` integrity checks) and, for a `.sslictcl` document, the
/// loader's `SSLIC1xxx` findings; all under the document's policy from
/// `policy` and its own directives. The same producer set and the same
/// policy step the server's publish paths take, so the CLI and the editor
/// report the same set. Optimiser `O1xx` rewrites are the domain of the
/// `optimise` verb — see [`diag_policy`]. Rows come back in a deterministic
/// `(line, column, code)` order.
fn collect_rows(
    document: &InputDocument,
    dialect: &'static tcl_dialect::DialectProfile,
    policy: PolicyBuilder,
    external_call_sites: Option<&CallSiteEvidence>,
    surroundings: Surroundings<'_>,
    options: RowOptions,
) -> DocumentRows {
    // The *analysis* form of the document, not the bytes on disk — see
    // `InputDocument::analysis_source`. `LineIndex` is built over it too:
    // `LineIndex::new(normalise_lone_cr(t))` is byte-identical to
    // `LineIndex::new_lsp(t)`, so the lexer's line model and the client's
    // coincide, and a span from either text resolves to the same position.
    let source = document.analysis_source();
    // The image's own text: its readers recognise it by address.
    let text = SourceImage::document(&source).shared_text();
    let source = text.as_deref().unwrap_or(&source);
    let line_index = LineIndex::new(source);
    let base = policy
        .decode(Some(&document.decode))
        .dialect(dialect, tcl_ide_sslictcl::FINDING_SOURCES);

    // A document whose bytes are not UTF-8 text: everything derived from the
    // decoded text would be about decoding artefacts rather than about the
    // user's code, pointing at positions the file does not have, so the
    // analyser never runs. The report carries what the bytes themselves
    // justify — the integrity codes and W305, the codes the editor's
    // abstention keeps — under the directives scanned from the text, and
    // declares what any document declares: the analyser's skip and the
    // optimiser, each code with the reason the policy gives —
    // `encoding-abstention`, the step that fires first.
    if document.abstains_on_encoding() {
        let directives = if options.ignore_source_suppressions {
            Directives::none()
        } else {
            Directives::scan(&document.source, dialect)
        };
        let policy = diag_policy(base.directives(directives));
        let doc = DocumentSource {
            text: &document.source,
            analysis_text: source,
            decode: Some(&document.decode),
            dialect,
            pass: SourcePass::IntegrityOnly,
        };
        let mut report = document_report_with_sources(
            &doc,
            Vec::new(),
            &policy,
            None,
            tcl_ide_sslictcl::FINDING_SOURCES,
        );
        report.declare_analyser_skip(&policy);
        report.declare_optimiser_skip(&policy);
        return document_rows_of(&report, source, &line_index, options);
    }

    // The analyser's production-time skip: the codes the policy hides by a
    // configuration layer or the default-off seed, which it need not compute
    // (`docs/design/compiler/diagnostic-policy.md` § What the producers
    // leave to the policy)
    // — the same seeded set the editor's `file_analysis` passes. Declared to
    // the report below with the codes the analyser's own file-directive fold
    // skips, so a gap is explained rather than read as clean.
    let skip = if options.include_suppressed_findings {
        std::collections::BTreeSet::new()
    } else {
        diag_policy(base.clone()).production_skip()
    };

    // The analyser and the compiler checks — the same `run_all_checks` set
    // the server lifts via `compiler_check_diagnostics` — over one unit built
    // with the cross-file evidence the caller gathered: the producer run the
    // MCP diagnostics tools share. Built once per document; `diag` is a batch
    // verb, not latency-sensitive.
    let registry = registry_for_dialect(dialect.name);
    let file_path = document.path.as_deref().map(|p| p.display().to_string());
    let findings = |workspace: Option<(&DiagWorkspace, usize)>| {
        let refine = |analysis: &AnalysisResult, diagnostics: Vec<Diagnostic>| match workspace {
            Some((shared, i)) => shared.refine(i, dialect, source, analysis, diagnostics, |code| {
                skip.iter().any(|skipped| skipped.as_str() == code)
            }),
            None => diagnostics,
        };
        let shared = workspace.map(|(shared, i)| StandaloneWorkspace {
            class_defs: shared.class_defs(i),
            refine: &refine,
        });
        standalone_findings_in_workspace(
            &StandaloneDocument {
                source,
                file_path: file_path.as_deref(),
                dialect,
                registry: registry.facts(),
                pack_overlay: tcl_cli_support::spec_pack_key(dialect.name),
                external_call_sites,
                script_encoding: document.decode.encoding,
                defer_file_suppressions: options.ignore_source_suppressions
                    || options.include_suppressed_findings,
            },
            &skip,
            shared.as_ref(),
        )
    };
    let standalone = match surroundings {
        Surroundings::Inputs(workspace) => findings(workspace),
        // The document's own analysis says which files it names; only one that
        // names some is analysed again, with those files around it.
        Surroundings::SourcedFiles => {
            let alone = findings(None);
            match DiagWorkspace::around(document, dialect, &alone.analysis) {
                Some(workspace) => findings(Some((&workspace, 0))),
                None => alone,
            }
        }
    };
    let directives = if options.ignore_source_suppressions {
        Directives::none()
    } else {
        Directives::from_analysis(&standalone.analysis, source)
    };
    let policy = diag_policy(base.directives(directives));

    // The style pass reads `document.source` — the bytes as read, not the
    // analysis form — because W118 is the one lint whose subject *is* the
    // line terminators; the loader reads the analysis form. The line length
    // and expected ending are the server's defaults: the CLI has no
    // per-document style settings to resolve.
    let doc = DocumentSource {
        text: &document.source,
        analysis_text: source,
        decode: Some(&document.decode),
        dialect,
        pass: SourcePass::Tcl {
            line_length: DEFAULT_LINE_LENGTH,
        },
    };
    let mut report = document_report_with_sources(
        &doc,
        standalone.produced,
        &policy,
        Some(&standalone.analysis),
        tcl_ide_sslictcl::FINDING_SOURCES,
    );
    report.declare_analyser_skip(&policy);
    // Nor did this verb run the optimiser (`diag_policy`): it is declared
    // too, so `--show-suppressed` says why a rewrite-only code is absent
    // rather than leaving it to read as clean.
    report.declare_optimiser_skip(&policy);
    document_rows_of(&report, source, &line_index, options)
}

/// This verb's policy over `builder`: the optimiser off, because the
/// rewrites are the `optimise` verb's — every O-code the checks pass emits is
/// then an `OptimiserOff` suppression in the report rather than a finding
/// that silently never existed, and every one only the optimiser emits is in
/// the optimiser's not-run row for the same reason
/// (`Report::declare_optimiser_skip`).
fn diag_policy(builder: PolicyBuilder) -> Policy {
    let mut policy = builder.build();
    policy.optimiser.enabled = false;
    policy
}

/// The shown findings of `report` as rows — 1-based line and column from
/// `line_index`, the resolved severity — in the deterministic
/// `(line, column, code)` order.
fn rows_of(report: &Report, source: &str, line_index: &LineIndex, include_fixes: bool) -> Vec<Row> {
    let mut rows: Vec<Row> = report
        .shown()
        .map(|shown| Row {
            region: region_of(shown.finding.span, source, line_index),
            severity: shown.severity,
            code: shown.finding.code.to_string(),
            message: shown.finding.message.clone(),
            data: shown.finding.structured_data(),
            fixes: if include_fixes {
                proven_fixes(&shown.finding.fixes, source, line_index)
            } else {
                Vec::new()
            },
        })
        .collect();
    rows.sort_by(|a, b| {
        (a.region.start(), a.code.as_str()).cmp(&(b.region.start(), b.code.as_str()))
    });
    rows
}

/// The fixes a tool may apply unattended. The others stay editor suggestions.
fn proven_fixes(
    fixes: &[tcl_model::diagnostic::CodeFix],
    source: &str,
    line_index: &LineIndex,
) -> Vec<ResultFix> {
    fixes
        .iter()
        .filter(|fix| fix.safety.is_bulk_applicable())
        .filter(|fix| source.get(fix.span.as_range()).is_some())
        .map(|fix| ResultFix {
            description: fix.description.clone(),
            region: region_of(fix.span, source, line_index),
            new_text: fix.new_text.clone(),
        })
        .collect()
}

/// `--show-suppressed`'s rows: every suppressed finding (the producer's own
/// severity and message), then every declared gap but the default-off seed
/// — identical for every file, and would bury the answer — then one row per
/// producer the verb did not run and reason, for the same cause: the
/// optimiser's codes are the same on every file, so they share a row rather
/// than taking one each (`docs/design/compiler/diagnostic-policy.md`
/// § Adapters). Positioned rows sort by `(line, column, code)`; gaps carry
/// no position and follow them, sorted by code; the not-run rows come last,
/// in the report's order.
fn hidden_rows_of(report: &Report, source: &str, line_index: &LineIndex) -> Vec<HiddenRow> {
    let mut rows: Vec<HiddenRow> = report
        .suppressed()
        .map(|(finding, reason)| HiddenRow {
            region: Some(region_of(finding.span, source, line_index)),
            in_source: matches!(
                reason,
                Reason::FileDirective | Reason::InlineDirective { .. }
            ),
            severity: Some(finding.severity),
            code: Some(finding.code.to_string()),
            not_run: None,
            message: Some(finding.message.clone()),
            reason: reason.to_string(),
        })
        .collect();
    rows.sort_by_key(|row| (row.region.as_ref().map(Region::start), row.code.clone()));

    // A checks-emitted code can carry both a suppressed finding above (kept)
    // and a declared skip (`Policy::production_skip` declares every
    // catalogued code the decision turns off, whichever producer emits it);
    // a gap renders only for a code no finding carries.
    let mut gaps: Vec<HiddenRow> = report
        .gaps()
        .filter(|(_, reason)| !matches!(reason, Reason::DefaultOff))
        .map(|(code, reason)| HiddenRow {
            region: None,
            in_source: false,
            severity: None,
            code: Some(code.to_string()),
            not_run: None,
            message: None,
            reason: reason.to_string(),
        })
        .collect();
    gaps.sort_by(|a, b| a.code.cmp(&b.code));
    rows.extend(gaps);
    rows.extend(report.not_run().into_iter().map(|row| HiddenRow {
        region: None,
        in_source: false,
        severity: None,
        code: None,
        message: Some(row.message()),
        reason: row.reason.to_string(),
        not_run: Some((
            row.producer.as_str(),
            row.codes.iter().map(ToString::to_string).collect(),
        )),
    }));
    rows
}

/// [`rows_of`] and [`hidden_rows_of`] together.
fn document_rows_of(
    report: &Report,
    source: &str,
    line_index: &LineIndex,
    options: RowOptions,
) -> DocumentRows {
    DocumentRows {
        analysis_context_unavailable: report.analysis_context_status_data(),
        shown: rows_of(report, source, line_index, options.include_fixes),
        hidden: hidden_rows_of(report, source, line_index),
    }
}

/// One file's rendered text lines: the shown rows interleaved with a
/// suppressed finding's row in `(line, column, code)` order, then a
/// declared gap's row (no position) and a not-run row at the end. `hidden`
/// is empty without `--show-suppressed`, in which case this is exactly the
/// shown rows — preserving every byte of today's output.
fn file_text_lines(file: &str, shown: &[DiagItem], hidden: &[SuppressedItem]) -> Vec<String> {
    let split = hidden.iter().take_while(|h| h.line.is_some()).count();
    let (positioned, unpositioned) = hidden.split_at(split);
    let mut lines = Vec::with_capacity(shown.len() + hidden.len());
    let (mut si, mut hi) = (0usize, 0usize);
    while si < shown.len() || hi < positioned.len() {
        let take_shown = match (shown.get(si), positioned.get(hi)) {
            (Some(d), Some(h)) => {
                (d.line, d.column, d.code.as_str())
                    <= (
                        h.line.expect("positioned"),
                        h.column.expect("positioned"),
                        h.code.as_deref().unwrap_or(""),
                    )
            }
            (Some(_), None) => true,
            (None, _) => false,
        };
        if take_shown {
            let d = &shown[si];
            lines.push(format_line(
                file, d.line, d.column, d.severity, &d.code, &d.message,
            ));
            si += 1;
        } else {
            let h = &positioned[hi];
            lines.push(format_hidden_line(
                file,
                h.line.expect("positioned"),
                h.column.expect("positioned"),
                h.code.as_deref().unwrap_or(""),
                h.message.as_deref().unwrap_or(""),
                &h.reason,
            ));
            hi += 1;
        }
    }
    for h in unpositioned {
        lines.push(match &h.codes {
            Some(codes) => format_not_run_line(
                file,
                h.message.as_deref().unwrap_or(""),
                codes.len(),
                &h.reason,
            ),
            None => format_gap_line(file, h.code.as_deref().unwrap_or(""), &h.reason),
        });
    }
    lines
}

/// One document's rows as its text and JSON report entry.
fn file_report(document: &InputDocument, rows: DocumentRows, show_suppressed: bool) -> FileReport {
    let diagnostics = rows
        .shown
        .into_iter()
        .map(|row| DiagItem {
            line: row.region.start_line,
            column: row.region.start_column,
            severity: severity_label(row.severity),
            code: row.code,
            message: row.message,
            data: row.data,
        })
        .collect();
    // `hidden` is always collected (`collect_rows` decides nothing); only
    // the flag decides whether this run renders it — a gap row no
    // finding carries is the CLI's answer to "why is this not firing".
    let suppressed = show_suppressed.then(|| {
        rows.hidden
            .into_iter()
            .map(|row| {
                let (producer, codes) = row.not_run.unzip();
                let (line, column) = row
                    .region
                    .map(|region| (region.start_line, region.start_column))
                    .unzip();
                SuppressedItem {
                    line,
                    column,
                    severity: row.severity.map(severity_label),
                    code: row.code,
                    producer,
                    codes,
                    message: row.message,
                    reason: row.reason,
                }
            })
            .collect()
    });
    FileReport {
        analysis_context_unavailable: rows.analysis_context_unavailable,
        file: document.label.clone(),
        diagnostics,
        suppressed,
    }
}

/// One document's rows as SARIF results: the shown findings, then under
/// `--show-suppressed` the suppressed ones. A gap or a producer that did not
/// run has no location, so it has no SARIF result.
fn sarif_entries(
    rows: DocumentRows,
    document: &InputDocument,
    report: &ReportArgs,
    cwd: &Path,
) -> Vec<ResultEntry> {
    let artifact = if document.label == "<stdin>" {
        report
            .stdin_name
            .clone()
            .unwrap_or_else(|| "stdin.tcl".to_owned())
    } else if document.path.is_some() {
        sarif::input_path(&document.label, cwd)
    } else {
        document.label.clone()
    };
    let location = |region| {
        vec![Location {
            path: artifact.clone(),
            region: Some(region),
        }]
    };
    let mut entries: Vec<ResultEntry> = rows
        .shown
        .into_iter()
        .map(|row| ResultEntry {
            rule_id: row.code,
            severity: severity_label(row.severity).into(),
            message: row.message,
            locations: location(row.region),
            logical_location: None,
            suppression: None,
            fixes: row.fixes,
        })
        .collect();
    if report.show_suppressed {
        entries.extend(rows.hidden.into_iter().filter_map(|row| {
            Some(ResultEntry {
                rule_id: row.code?,
                severity: severity_label(row.severity?).into(),
                message: row.message?,
                locations: location(row.region?),
                logical_location: None,
                suppression: Some(Suppression {
                    in_source: row.in_source,
                    justification: row.reason,
                }),
                fixes: Vec::new(),
            })
        }));
    }
    entries
}

fn read_baseline(path: &Path, cwd: &Path, report: &ReportArgs) -> Result<Vec<Occurrence>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    baseline::parse(
        &text,
        cwd,
        report.path_prefix.as_deref(),
        report.stdin_name.as_deref(),
    )
}

/// The rendered comparison, and whether an added or changed finding reaches
/// the failure threshold.
fn render_baseline(
    entries: &[ResultEntry],
    saved: &[Occurrence],
    cwd: &Path,
    report: &ReportArgs,
    json: bool,
) -> (String, bool) {
    let current = baseline::from_entries(
        entries,
        report.path_prefix.as_deref(),
        sarif::repository_root(cwd),
    );
    let comparison = baseline::compare(saved, &current);
    let failed = comparison
        .added
        .iter()
        .chain(comparison.changed.iter().map(|change| &change.new))
        .any(|row| {
            [
                Severity::Error,
                Severity::Warning,
                Severity::Info,
                Severity::Hint,
            ]
            .into_iter()
            .find(|severity| severity_label(*severity) == row.severity)
            .is_some_and(|severity| reaches_failure_threshold(severity, report.fail_on))
        });
    (baseline::render(&comparison, json), failed)
}

fn render_text(files: &[FileReport]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for item in files {
        if let Some(status) = &item.analysis_context_unavailable {
            lines.push(format!(
                "{}: analysis input unavailable: {status}",
                item.file
            ));
        }
        lines.extend(file_text_lines(
            &item.file,
            &item.diagnostics,
            item.suppressed.as_deref().unwrap_or(&[]),
        ));
    }
    if lines.is_empty() {
        lines.push("no diagnostics".to_owned());
    }
    lines.join("\n")
}

/// `tcl diag` / `tcl lint` — report every diagnostic across all inputs.
pub fn run_diag(input: &InputArgs, diag: &DiagArgs, report: &ReportArgs) -> anyhow::Result<u8> {
    let sarif_output = report.format == Some(ReportFormat::Sarif);
    let json = diag.json || report.format == Some(ReportFormat::Json);
    if sarif_output && report.baseline.is_some() {
        anyhow::bail!("baseline comparisons use text or JSON output");
    }
    let cwd = std::env::current_dir()?;
    let saved = report
        .baseline
        .as_deref()
        .map(|path| {
            read_baseline(path, &cwd, report)
                .map_err(|error| anyhow::anyhow!("invalid baseline {}: {error}", path.display()))
        })
        .transpose()?;
    let documents = input.read_documents_with_extensions(&report.extensions)?;
    let layers = ConfigLayers::new(invocation_layer(&diag.disable, &diag.enable, "diagnostics"));

    let mut entries: Vec<ResultEntry> = Vec::new();
    let mut files: Vec<FileReport> = Vec::with_capacity(documents.len());
    let mut failed = false;
    let mut diagnostic_count = 0usize;
    let mut suppressed_count = 0usize;

    let explicit_dialect = input.dialect_profile()?;
    let analysed = collect_document_rows(
        &documents,
        explicit_dialect,
        &layers,
        RowOptions::for_report(report),
    )?;
    for (document, rows) in documents.iter().zip(analysed) {
        let shown = rows.shown.len();
        diagnostic_count += shown;
        failed |= rows
            .shown
            .iter()
            .any(|row| reaches_failure_threshold(row.severity, report.fail_on));
        if sarif_output || saved.is_some() {
            // Neither format has a row for a document that was not analysed,
            // and a report without one would read as clean.
            if let Some(status) = &rows.analysis_context_unavailable {
                anyhow::bail!("{}: analysis input unavailable: {status}", document.label);
            }
            let document_entries = sarif_entries(rows, document, report, &cwd);
            suppressed_count += document_entries.len() - shown;
            entries.extend(document_entries);
        } else {
            let file = file_report(document, rows, report.show_suppressed);
            failed |= file.analysis_context_unavailable.is_some();
            suppressed_count += file.suppressed.as_ref().map_or(0, Vec::len);
            files.push(file);
        }
    }

    // Honour the shared `-o/--output FILE` flag (default stdout) like every
    // other verb, rather than always printing to stdout (issue 196).
    let target = OutputTarget::from_arg(input.output.as_deref());
    let rendered = if let Some(saved) = &saved {
        let (rendered, changes_failed) = render_baseline(&entries, saved, &cwd, report, json);
        failed = changes_failed;
        rendered
    } else if sarif_output {
        sarif::render(
            "tcl",
            &entries,
            report.path_prefix.as_deref(),
            sarif::repository_root(&cwd),
        )
    } else if json {
        tcl_cli_support::ensure_ascii(&serde_json::to_string_pretty(&files)?)
    } else {
        render_text(&files)
    };
    write_text_output(&target, &rendered)?;

    if report.show_suppressed {
        tcl_cli_support::errln!(
            "diagnostics={diagnostic_count} suppressed={suppressed_count} across {} input(s)",
            documents.len()
        );
    } else {
        tcl_cli_support::errln!(
            "diagnostics={diagnostic_count} across {} input(s)",
            documents.len()
        );
    }
    Ok(u8::from(failed))
}

/// `tcl validate` — error-severity diagnostics only, fail-fast exit code.
pub fn run_validate(input: &InputArgs, diag: &DiagArgs) -> anyhow::Result<u8> {
    let documents = input.read_documents()?;
    let layers = ConfigLayers::new(invocation_layer(&diag.disable, &diag.enable, "diagnostics"));

    let mut errors: Vec<ValidateError> = Vec::new();
    let explicit_dialect = input.dialect_profile()?;
    let analysed =
        collect_document_rows(&documents, explicit_dialect, &layers, RowOptions::default())?;
    for (document, rows) in documents.iter().zip(analysed) {
        if let Some(status) = rows.analysis_context_unavailable {
            anyhow::bail!("analysis input unavailable: {status}");
        }
        for r in rows.shown {
            if r.severity == Severity::Error {
                errors.push(ValidateError {
                    file: document.label.clone(),
                    line: r.region.start_line,
                    column: r.region.start_column,
                    severity: severity_label(r.severity),
                    code: r.code,
                    message: r.message,
                    data: r.data,
                });
            }
        }
    }

    let target = OutputTarget::from_arg(input.output.as_deref());
    if diag.json {
        let payload = ValidatePayload {
            ok: errors.is_empty(),
            inputs: documents.len(),
            error_count: errors.len(),
            errors,
        };
        write_text_output(
            &target,
            &tcl_cli_support::ensure_ascii(&serde_json::to_string_pretty(&payload)?),
        )?;
        return Ok(u8::from(!payload.ok));
    }

    if errors.is_empty() {
        tcl_cli_support::errln!("validation ok");
        return Ok(0);
    }

    let rendered = errors
        .iter()
        .map(|e| format_line(&e.file, e.line, e.column, e.severity, &e.code, &e.message))
        .collect::<Vec<_>>()
        .join("\n");
    write_text_output(&target, &rendered)?;
    tcl_cli_support::errln!("validation failed: {} error(s)", errors.len());
    Ok(1)
}

#[cfg(test)]
mod original_document_signature_tests {
    use super::*;

    #[test]
    fn cli_cross_file_procedure_discovery_keeps_the_document_bom_and_body_purpose() {
        crate::install_surfaces();
        // naming.source.original-configured-script-completeness
        // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
        // Actual CLI discovery adapter; no interprocedural fold or interpreter execution claim.
        let document = InputDocument {
            label: "<original-document>".to_owned(),
            source: "\u{feff}proc visible {} {}\rif 1 {\u{feff}proc hidden {} {}}\rif 1 {proc nested {} {}}".to_owned(),
            path: None,
            decode: tcl_source_store::source_decode::DecodeReport::default(),
        };
        let environment = tcl_registry::model::resolve_known_environment("tcl9.1").unwrap();
        let names = document_proc_names(&document, environment.unit_profile());
        assert!(names.iter().any(|name| name == "::visible"));
        assert!(names.iter().any(|name| name == "::nested"));
        assert!(!names.iter().any(|name| name == "::hidden"));
        assert!(document.source.contains('\r'));
        assert!(!document.analysis_source().contains('\r'));
    }
}

#[cfg(test)]
mod check_payload_wire_tests {
    use super::*;
    use tcl_ide_diagnostics::check_payload::CheckPayloadData;
    use tcl_ide_diagnostics::diagnostic_policy::{Finding, Outcome};
    use tcl_ide_diagnostics_fixtures::check_payload::family_fixtures;

    /// Implementation contract: every compiler-check family's payload
    /// survives the `diag --json` row, as JSON text, without the message.
    #[test]
    fn every_check_family_payload_survives_the_json_row() {
        let fixtures = family_fixtures();
        let source = "x".repeat(64);
        let report = Report::new(
            fixtures
                .iter()
                .cloned()
                .map(|diagnostic| {
                    (
                        Finding::from(diagnostic),
                        Outcome::Shown {
                            severity: Severity::Warning,
                            tag: None,
                        },
                    )
                })
                .collect(),
        );
        let rows = rows_of(&report, &source, &LineIndex::new_lsp(&source), false);
        assert_eq!(rows.len(), fixtures.len());
        for row in rows {
            let item = DiagItem {
                line: row.region.start_line,
                column: row.region.start_column,
                severity: severity_label(row.severity),
                code: row.code,
                message: "reworded".to_owned(),
                data: row.data,
            };
            let text = serde_json::to_string(&item).unwrap();
            let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
            let code = parsed["code"].as_str().unwrap();
            let decoded = CheckPayloadData::from_value(&parsed["data"], code)
                .unwrap_or_else(|| panic!("{code}: {text}"));
            let original = fixtures
                .iter()
                .find(|diagnostic| diagnostic.code.as_str() == code)
                .unwrap();
            assert!(decoded.describes(&original.evidence.payload), "{text}");
        }
    }
}
