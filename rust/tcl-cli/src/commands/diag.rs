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
//! Drive the analyser in `tcl-compiler`. Unlike the transform verbs, these
//! analyse each input document separately (a per-file loop), each under its
//! own policy (`docs/design/compiler/diagnostic-policy.md` § Adapters): the
//! rows are the report's shown findings, and this verb decides nothing.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use serde::Serialize;
use tcl_cli_support::sarif::{self, Location, Region, ResultEntry, ResultFix, Suppression};
use tcl_cli_support::{
    InputDocument, OutputTarget, read_diagnostic_documents, registry_for_dialect, write_text_output,
};
use tcl_compiler::analyser::Severity;
use tcl_compiler::compiler_checks::DiagCode;
use tcl_compiler::unit_scope::CallSiteEvidence;

use tcl_lexer::LineIndex;
use tcl_lsp_core::bigip::is_bigip_dialect;
use tcl_lsp_core::cross_file_calls::WorkspaceView;
use tcl_lsp_core::diagnostic_policy::{Directives, Policy, PolicyBuilder, Reason, Report};
use tcl_lsp_core::diagnostic_report::{
    DocumentSource, SourcePass, StandaloneAnalysis, StandaloneDocument, bigip_configuration_report,
    document_report, standalone_analysis,
};
use tcl_lsp_core::registry_with_imports;
use tcl_lsp_core::source_style::DEFAULT_LINE_LENGTH;
use tcl_registry::registry::CommandRegistry;

use crate::cli::{DiagArgs, InputArgs, LintFailureThreshold, ReportArgs};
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
    end_line: u32,
    end_column: u32,
    line: u32,
    column: u32,
    severity: Severity,
    code: String,
    message: String,
    fixes: Vec<ResultFix>,
}

/// One `--show-suppressed` row: a suppressed finding (positioned, the
/// producer's own severity and message), a declared gap (no position,
/// severity or message), or a producer the verb did not run (no position or
/// severity, the producer's sentence as the message, and its codes).
struct HiddenRow {
    end_line: Option<u32>,
    end_column: Option<u32>,
    in_source: bool,
    line: Option<u32>,
    column: Option<u32>,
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
    shown: Vec<Row>,
    hidden: Vec<HiddenRow>,
}

#[derive(Clone, Copy, Default)]
struct RowOptions {
    ignore_source_suppressions: bool,
    include_suppressed_findings: bool,
    include_fixes: bool,
}

impl RowOptions {
    fn for_report(report: &ReportArgs, has_sarif_rows: bool) -> Self {
        Self {
            ignore_source_suppressions: report.ignore_source_suppressions,
            include_suppressed_findings: has_sarif_rows && report.show_suppressed,
            include_fixes: report.format.as_deref() == Some("sarif"),
        }
    }
}

fn diagnostic_dialects(
    documents: &[InputDocument],
    explicit: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<&'static tcl_dialect::DialectProfile> {
    documents
        .iter()
        .map(|document| document.diagnostic_dialect(explicit))
        .collect()
}

/// Every document's rows, in input order. The machine's processors share the
/// documents (#2961).
fn collect_document_rows(
    documents: &[InputDocument],
    dialects: &[&'static tcl_dialect::DialectProfile],
    layers: &ConfigLayers,
    options: RowOptions,
) -> anyhow::Result<Vec<DocumentRows>> {
    let inputs: Vec<_> = documents.iter().zip(dialects.iter().copied()).collect();
    // A lone document has no other file to be told of.
    let names = if inputs.len() < 2 {
        vec![Vec::new(); inputs.len()]
    } else {
        in_parallel(&inputs, |(document, dialect)| {
            document_proc_names(document, dialect)
        })?
    };
    let (workspace, sole) = workspace_or_sole(documents, dialects, layers, options)?;
    let evidence = cross_file_call_site_evidence(&inputs, &names, workspace.as_ref())?;
    if let ([(document, dialect)], Some(sole)) = (inputs.as_slice(), sole) {
        let base = layers.builder_for(document.path.as_deref());
        return Ok(vec![collect_rows(
            document,
            dialect,
            &base,
            None,
            workspace.as_ref().and_then(|ws| ws.view(0)),
            Some(sole),
            options,
        )]);
    }
    let inputs: Vec<_> = inputs
        .into_iter()
        .zip(&names)
        .enumerate()
        .map(|(i, ((document, dialect), names))| {
            let slice = evidence
                .as_ref()
                .map(|all| all.slice_for(names.iter().map(String::as_str)));
            // Reading a project layer may print a warning, so it stays here.
            let base = layers.builder_for(document.path.as_deref());
            let view = workspace.as_ref().and_then(|ws| ws.view(i));
            (document, dialect, base, slice, view)
        })
        .collect();
    in_parallel(&inputs, |(document, dialect, base, slice, view)| {
        collect_rows(
            document,
            dialect,
            base,
            slice.as_ref(),
            *view,
            None,
            options,
        )
    })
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
    inputs: &[(&InputDocument, &'static tcl_dialect::DialectProfile)],
    names: &[Vec<String>],
    workspace: Option<&DiagWorkspace>,
) -> anyhow::Result<Option<CallSiteEvidence>> {
    let tcl_inputs: Vec<_> = inputs
        .iter()
        .enumerate()
        .filter(|(_, (_, dialect))| !is_bigip_dialect(dialect.name))
        .collect();
    if tcl_inputs.len() < 2 {
        return Ok(None);
    }
    let known: HashSet<String> = names.iter().flatten().cloned().collect();
    // Naming several files on one command line asserts they are one program,
    // so an unenumerable dispatch in any of them may reach any of their
    // procedures.  The editor derives the same bound from the `source` graph
    // (`tcl_lsp_db::file_dispatch_reach`); here the user has stated it.
    let mut reach: Vec<String> = known.iter().cloned().collect();
    reach.sort();
    let scans = in_parallel(&tcl_inputs, |(i, (document, dialect))| {
        let source = document.analysis_source();
        let file_path = document.path.as_deref().map(|p| p.display().to_string());
        // Each file's call sites are read on its *own* command surface: a
        // stub declared there names the callbacks and script bodies this scan
        // must credit, exactly as the catalogue does for a shipped command.
        let declared = tcl_compiler::analyser::utils::document_declared_surface(
            &source,
            file_path.as_deref(),
            dialect.name,
        );
        tcl_compiler::unit_scope::scan_source_call_sites(
            &source,
            &document_registry(dialect, workspace.and_then(|ws| ws.view(*i))),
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

/// The registry a document of `workspace` is read with: `dialect`'s, and the
/// commands that the files it loads import.
fn document_registry(
    dialect: &'static tcl_dialect::DialectProfile,
    workspace: Option<WorkspaceView<'_>>,
) -> Arc<CommandRegistry> {
    let registry = registry_for_dialect(dialect.name);
    let Some(view) = workspace else {
        return registry;
    };
    let imports = view.index.loaded_imports(view.uri, &registry);
    registry_with_imports(&registry, dialect.name, &imports)
}

/// The qualified names of every procedure `document` declares, from the same
/// [`tcl_compiler::signature_scan`] the analyser and the LSP index use.
fn document_proc_names(
    document: &InputDocument,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<String> {
    if is_bigip_dialect(dialect.name) {
        return Vec::new();
    }
    tcl_compiler::signature_scan::extract_signatures(
        &document.analysis_source(),
        &registry_for_dialect(dialect.name),
    )
    .procs
    .into_keys()
    .collect()
}

/// What `diag` analyses a Tcl document with: everything but the facts the
/// rest of the command line contributes.
struct AnalysisInputs<'a> {
    source: Cow<'a, str>,
    file_path: Option<String>,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: Arc<CommandRegistry>,
    source_encoding: Option<tcl_dialect::DeclaredEncoding>,
    /// The analyser's production-time skip: the codes the policy hides by a
    /// configuration layer or the default-off seed, which it need not compute
    /// (`docs/design/compiler/diagnostic-policy.md` § What the producers
    /// leave to the policy) — the same seeded set the editor's
    /// `file_analysis` passes. Declared to the report with the codes the
    /// analyser's own file-directive fold skips, so a gap is explained rather
    /// than read as clean.
    skip: BTreeSet<DiagCode>,
    defer_file_suppressions: bool,
}

impl<'a> AnalysisInputs<'a> {
    fn new(
        document: &'a InputDocument,
        dialect: &'static tcl_dialect::DialectProfile,
        base: &PolicyBuilder,
        options: RowOptions,
    ) -> Self {
        let skip = if options.include_suppressed_findings {
            BTreeSet::new()
        } else {
            let base = base.clone().decode(Some(&document.decode)).dialect(dialect);
            diag_policy(base).production_skip()
        };
        Self {
            source: document.analysis_source(),
            file_path: document.path.as_deref().map(|p| p.display().to_string()),
            dialect,
            registry: registry_for_dialect(dialect.name),
            source_encoding: document.decode.declared,
            skip,
            defer_file_suppressions: options.ignore_source_suppressions
                || options.include_suppressed_findings,
        }
    }

    /// The document the MCP diagnostics tools' producer run takes too: the
    /// analyser and the compiler checks — the same `run_all_checks` set the
    /// server lifts via `compiler_check_diagnostics` — over one unit built
    /// with the cross-file evidence the caller gathered.
    fn document<'s>(
        &'s self,
        external_call_sites: Option<&'s CallSiteEvidence>,
        workspace: Option<WorkspaceView<'s>>,
    ) -> StandaloneDocument<'s> {
        StandaloneDocument {
            source: &self.source,
            file_path: self.file_path.as_deref(),
            dialect: self.dialect,
            registry: &self.registry,
            bigip_version: None,
            source_encoding: self.source_encoding,
            pack_overlay: self.registry.overlay_generation().unwrap_or(0),
            defer_file_suppressions: self.defer_file_suppressions,
            external_call_sites,
            workspace,
        }
    }
}

/// The report's own analysis of a command line's only input, and the registry
/// it was made with.
struct SoleAnalysis {
    analysis: StandaloneAnalysis,
    registry: Arc<CommandRegistry>,
}

/// The files the inputs source, and the analysis of a lone input.
///
/// The first analysis of a lone input says which files it sources, and stands
/// as the report's when there are none. Otherwise the one that knows those
/// files does, and the index gets it too if they give the input commands.
fn workspace_or_sole(
    documents: &[InputDocument],
    dialects: &[&'static tcl_dialect::DialectProfile],
    layers: &ConfigLayers,
    options: RowOptions,
) -> anyhow::Result<(Option<DiagWorkspace>, Option<SoleAnalysis>)> {
    let ([document], [dialect]) = (documents, dialects) else {
        return Ok((DiagWorkspace::build(documents, dialects, None)?, None));
    };
    if document.abstains_on_encoding() || is_bigip_dialect(dialect.name) {
        return Ok((DiagWorkspace::build(documents, dialects, None)?, None));
    }
    let base = layers.builder_for(document.path.as_deref());
    let mut inputs = AnalysisInputs::new(document, dialect, &base, options);
    let mut analysis = standalone_analysis(&inputs.document(None, None), &inputs.skip);
    let mut workspace = DiagWorkspace::build(documents, dialects, Some(&analysis.analysis))?;
    if let Some(workspace) = &mut workspace {
        let plain = Arc::clone(&inputs.registry);
        inputs.registry = document_registry(dialect, workspace.view(0));
        analysis = standalone_analysis(&inputs.document(None, workspace.view(0)), &inputs.skip);
        if !Arc::ptr_eq(&plain, &inputs.registry) {
            workspace.replace_sole(&analysis.analysis);
        }
    }
    let registry = inputs.registry;
    Ok((workspace, Some(SoleAnalysis { analysis, registry })))
}

/// Every diagnostic the editor surfaces for one document, as rows: the
/// analyser's syntactic / semantic checks, the compiler-checks pass (shimmer
/// `S1xx`, taint `T1xx` / `W2xx`, iRules data-flow) and — the report's own —
/// the source-text pass (`W111` line length, `W112` trailing whitespace,
/// `W115` comment continuation, `W118` line endings, plus the byte-backed
/// `W107` / `W109` integrity checks) and, for a `.sslictcl` document, the
/// loader's `SSLIC1xxx` findings; all under the document's policy from
/// `base` and its own directives. The same producer set and the same
/// policy step the server's publish paths take, so the CLI and the editor
/// report the same set. Optimiser `O1xx` rewrites are the domain of the
/// `optimise` verb — see [`diag_policy`]. Rows come back in a deterministic
/// `(line, column, code)` order.
fn collect_rows(
    document: &InputDocument,
    dialect: &'static tcl_dialect::DialectProfile,
    base: &PolicyBuilder,
    external_call_sites: Option<&CallSiteEvidence>,
    workspace: Option<WorkspaceView<'_>>,
    analysed: Option<SoleAnalysis>,
    options: RowOptions,
) -> DocumentRows {
    let RowOptions {
        ignore_source_suppressions,
        include_fixes,
        ..
    } = options;
    // The *analysis* form of the document, not the bytes on disk — see
    // `InputDocument::analysis_source`. `LineIndex` is built over it too:
    // `LineIndex::new(normalise_lone_cr(t))` is byte-identical to
    // `LineIndex::new_lsp(t)`, so the lexer's line model and the client's
    // coincide, and a span from either text resolves to the same position.
    let source = document.analysis_source();
    let source = source.as_ref();
    let line_index = LineIndex::new(source);
    let policy_base = base;
    let base = policy_base
        .clone()
        .decode(Some(&document.decode))
        .dialect(dialect);
    let doc = DocumentSource {
        text: &document.source,
        analysis_text: source,
        decode: Some(&document.decode),
        dialect,
        pass: SourcePass::IntegrityOnly,
    };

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
        let directives = if ignore_source_suppressions {
            Directives::none()
        } else {
            Directives::scan(&document.source, dialect)
        };
        let policy = diag_policy(base.directives(directives));
        let mut report = document_report(&doc, Vec::new(), &policy);
        report.declare_analyser_skip(&policy);
        report.declare_optimiser_skip(&policy);
        return document_rows_of(&report, source, &line_index, include_fixes);
    }
    if is_bigip_dialect(dialect.name) {
        let policy = diag_policy(base);
        let mut report = bigip_configuration_report(&doc, &policy, ignore_source_suppressions);
        report.declare_optimiser_skip(&policy);
        return document_rows_of(&report, source, &line_index, include_fixes);
    }

    let mut inputs = AnalysisInputs::new(document, dialect, policy_base, options);
    let (analysed, registry) = match analysed {
        Some(SoleAnalysis { analysis, registry }) => (Some(analysis), registry),
        None => (None, document_registry(dialect, workspace)),
    };
    inputs.registry = registry;
    let doc_inputs = inputs.document(external_call_sites, workspace);
    let standalone = analysed
        .unwrap_or_else(|| standalone_analysis(&doc_inputs, &inputs.skip))
        .into_findings(&doc_inputs, &inputs.skip);
    let directives = if ignore_source_suppressions {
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
        pass: SourcePass::Tcl {
            line_length: DEFAULT_LINE_LENGTH,
            stub_commands: &standalone.analysis.stub_commands,
        },
        ..doc
    };
    let mut report = document_report(&doc, standalone.produced, &policy);
    report.declare_analyser_skip(&policy);
    // Nor did this verb run the optimiser (`diag_policy`): it is declared
    // too, so `--show-suppressed` says why a rewrite-only code is absent
    // rather than leaving it to read as clean.
    report.declare_optimiser_skip(&policy);
    document_rows_of(&report, source, &line_index, include_fixes)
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
        .map(|shown| {
            let pos = line_index.position_at_utf16(shown.finding.span.start(), source);
            let end = line_index.position_at_utf16(shown.finding.span.end(), source);
            Row {
                end_line: end.line + 1,
                end_column: end.character.get() + 1,
                line: pos.line + 1,
                column: pos.character.get() + 1,
                severity: shown.severity,
                code: shown.finding.code.to_string(),
                message: shown.finding.message.clone(),
                fixes: if include_fixes {
                    finding_fixes(&shown.finding.fixes, source, line_index)
                } else {
                    Vec::new()
                },
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        (a.line, a.column, a.code.as_str()).cmp(&(b.line, b.column, b.code.as_str()))
    });
    rows
}

fn finding_fixes(
    fixes: &[tcl_lsp_core::diagnostic_policy::Fix],
    source: &str,
    line_index: &LineIndex,
) -> Vec<ResultFix> {
    fixes
        .iter()
        .filter(|fix| fix.safety.is_bulk_applicable())
        .filter_map(|fix| {
            source.get(fix.span.as_range())?;
            let start = line_index.position_at_utf16(fix.span.start(), source);
            let end = line_index.position_at_utf16(fix.span.end(), source);
            Some(ResultFix {
                description: fix.description.clone(),
                region: Region {
                    start_line: start.line + 1,
                    start_column: start.character.get() + 1,
                    end_line: end.line + 1,
                    end_column: end.character.get() + 1,
                },
                new_text: fix.new_text.clone(),
            })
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
        .map(|(finding, reason)| {
            let pos = line_index.position_at_utf16(finding.span.start(), source);
            let end = line_index.position_at_utf16(finding.span.end(), source);
            HiddenRow {
                end_line: Some(end.line + 1),
                end_column: Some(end.character.get() + 1),
                in_source: matches!(
                    reason,
                    Reason::FileDirective | Reason::InlineDirective { .. }
                ),
                line: Some(pos.line + 1),
                column: Some(pos.character.get() + 1),
                severity: Some(finding.severity),
                code: Some(finding.code.to_string()),
                not_run: None,
                message: Some(finding.message.clone()),
                reason: reason.to_string(),
            }
        })
        .collect();
    rows.sort_by(|a, b| (a.line, a.column, &a.code).cmp(&(b.line, b.column, &b.code)));

    // A checks-emitted code can carry both a suppressed finding above (kept)
    // and a declared skip (`Policy::production_skip` declares every
    // catalogued code the decision turns off, whichever producer emits it);
    // a gap renders only for a code no finding carries.
    let mut gaps: Vec<HiddenRow> = report
        .gaps()
        .filter(|(_, reason)| !matches!(reason, Reason::DefaultOff))
        .map(|(code, reason)| HiddenRow {
            end_line: None,
            end_column: None,
            in_source: false,
            line: None,
            column: None,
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
        end_line: None,
        end_column: None,
        in_source: false,
        line: None,
        column: None,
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
    include_fixes: bool,
) -> DocumentRows {
    DocumentRows {
        shown: rows_of(report, source, line_index, include_fixes),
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

fn file_report(
    document: &InputDocument,
    rows: DocumentRows,
    show_suppressed: bool,
) -> (FileReport, usize) {
    let diagnostics = rows
        .shown
        .into_iter()
        .map(|row| DiagItem {
            line: row.line,
            column: row.column,
            severity: severity_label(row.severity),
            code: row.code,
            message: row.message,
        })
        .collect();
    let suppressed_count = if show_suppressed {
        rows.hidden.len()
    } else {
        0
    };
    let suppressed = show_suppressed.then(|| {
        rows.hidden
            .into_iter()
            .map(|row| {
                let (producer, codes) = row.not_run.unzip();
                SuppressedItem {
                    line: row.line,
                    column: row.column,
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
    (
        FileReport {
            file: document.label.clone(),
            diagnostics,
            suppressed,
        },
        suppressed_count,
    )
}

fn sarif_rows(
    rows: DocumentRows,
    document: &InputDocument,
    report: &ReportArgs,
    cwd: &std::path::Path,
) -> (Vec<ResultEntry>, usize) {
    let artifact = if document.label == "<stdin>" {
        report
            .stdin_name
            .as_deref()
            .unwrap_or("stdin.tcl")
            .to_owned()
    } else if document.path.is_some() {
        sarif::input_path(&document.label, cwd)
    } else {
        document.label.clone()
    };
    let location = |region| Location {
        path: artifact.clone(),
        region: Some(region),
    };
    let shown: Vec<ResultEntry> = rows
        .shown
        .into_iter()
        .map(|row| ResultEntry {
            rule_id: row.code,
            severity: severity_label(row.severity).into(),
            message: row.message,
            locations: vec![location(Region {
                start_line: row.line,
                start_column: row.column,
                end_line: row.end_line,
                end_column: row.end_column,
            })],
            logical_location: None,
            suppression: None,
            fixes: row.fixes,
        })
        .collect();
    let shown_count = shown.len();
    let mut entries = shown;
    if report.show_suppressed {
        entries.extend(rows.hidden.into_iter().filter_map(|row| {
            Some(ResultEntry {
                rule_id: row.code?,
                severity: severity_label(row.severity?).into(),
                message: row.message?,
                locations: vec![location(Region {
                    start_line: row.line?,
                    start_column: row.column?,
                    end_line: row.end_line?,
                    end_column: row.end_column?,
                })],
                logical_location: None,
                suppression: Some(Suppression {
                    in_source: row.in_source,
                    justification: row.reason,
                }),
                fixes: Vec::new(),
            })
        }));
    }
    let suppressed_count = entries.len() - shown_count;
    (entries, suppressed_count)
}

/// `tcl diag` / `tcl lint` — report every diagnostic across all inputs.
pub fn run_diag(input: &InputArgs, diag: &DiagArgs, report: &ReportArgs) -> anyhow::Result<u8> {
    if report.baseline.is_some() && report.format.as_deref() == Some("sarif") {
        eprintln!("error: baseline comparisons use text or JSON output");
        return Ok(2);
    }
    let baseline = if let Some(path) = &report.baseline {
        let cwd = std::env::current_dir()?;
        match read_diag_baseline(path, &cwd, report) {
            Ok(rows) => Some(rows),
            Err(error) => {
                eprintln!("error: invalid baseline {}: {error}", path.display());
                return Ok(2);
            }
        }
    } else {
        None
    };
    let explicit_dialect = input.dialect_profile()?;
    let documents = read_diagnostic_documents(
        &input.inputs,
        &input.source,
        !input.no_recursive,
        &report.extensions,
        input.declared_encoding(),
        explicit_dialect,
    )?;
    let layers = ConfigLayers::new(invocation_layer(&diag.disable, &diag.enable, "diagnostics"));

    let mut sarif_entries = Vec::new();
    let sarif_cwd = (report.format.as_deref() == Some("sarif") || baseline.is_some())
        .then(std::env::current_dir)
        .transpose()?;
    let mut files: Vec<FileReport> = Vec::with_capacity(documents.len());
    let mut failed = false;
    let mut diagnostic_count = 0usize;
    let mut suppressed_count = 0usize;

    let dialects = diagnostic_dialects(&documents, explicit_dialect);
    let options = RowOptions::for_report(report, sarif_cwd.is_some());
    let analysed = collect_document_rows(&documents, &dialects, &layers, options)?;
    for (document, rows) in documents.iter().zip(analysed) {
        diagnostic_count += rows.shown.len();
        failed |= rows
            .shown
            .iter()
            .any(|row| reaches_failure_threshold(row.severity, report.fail_on));
        if let Some(cwd) = &sarif_cwd {
            let (entries, suppressed) = sarif_rows(rows, document, report, cwd);
            suppressed_count += suppressed;
            sarif_entries.extend(entries);
            continue;
        }

        let (file, suppressed) = file_report(document, rows, report.show_suppressed);
        suppressed_count += suppressed;
        files.push(file);
    }

    // Honour the shared `-o/--output FILE` flag (default stdout) like every
    // other verb, rather than always printing to stdout (issue 196).
    let target = OutputTarget::from_arg(input.output.as_deref());
    let json = diag.json || report.format.as_deref() == Some("json");
    let rendered = if let Some(old) = baseline.as_ref() {
        let cwd = sarif_cwd.as_ref().expect("baseline resolves cwd");
        let (rendered, baseline_failed) = render_baseline(&sarif_entries, old, cwd, report, json);
        failed = baseline_failed;
        rendered
    } else if let Some(cwd) = &sarif_cwd {
        sarif::render(
            "tcl",
            &sarif_entries,
            report.path_prefix.as_deref(),
            sarif::repository_root(cwd),
        )
    } else if json {
        tcl_cli_support::ensure_ascii(&serde_json::to_string_pretty(&files)?)
    } else {
        render_file_reports(&files, diagnostic_count == 0 && suppressed_count == 0)
    };
    write_text_output(&target, &rendered)?;

    if report.show_suppressed {
        eprintln!(
            "diagnostics={diagnostic_count} suppressed={suppressed_count} across {} input(s)",
            documents.len()
        );
    } else {
        eprintln!(
            "diagnostics={diagnostic_count} across {} input(s)",
            documents.len()
        );
    }
    Ok(u8::from(failed))
}

fn read_diag_baseline(
    path: &std::path::Path,
    cwd: &std::path::Path,
    report: &ReportArgs,
) -> Result<Vec<tcl_cli_support::baseline::Occurrence>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    tcl_cli_support::baseline::parse(
        &text,
        cwd,
        report.path_prefix.as_deref(),
        report.stdin_name.as_deref(),
    )
}

fn render_baseline(
    entries: &[ResultEntry],
    old: &[tcl_cli_support::baseline::Occurrence],
    cwd: &std::path::Path,
    report: &ReportArgs,
    json: bool,
) -> (String, bool) {
    let current = tcl_cli_support::baseline::from_entries(
        entries,
        report.path_prefix.as_deref(),
        sarif::repository_root(cwd),
    );
    let comparison = tcl_cli_support::baseline::compare(old, &current);
    let failed = comparison
        .added
        .iter()
        .chain(comparison.changed.iter().map(|change| &change.new))
        .any(|row| {
            let severity = [Severity::Error, Severity::Warning, Severity::Hint]
                .into_iter()
                .find(|severity| severity.as_str() == row.severity)
                .unwrap_or(Severity::Info);
            reaches_failure_threshold(severity, report.fail_on)
        });
    (tcl_cli_support::baseline::render(&comparison, json), failed)
}

fn render_file_reports(files: &[FileReport], empty: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    for item in files {
        lines.extend(file_text_lines(
            &item.file,
            &item.diagnostics,
            item.suppressed.as_deref().unwrap_or(&[]),
        ));
    }
    if empty {
        lines.push("no diagnostics".to_owned());
    }
    lines.join("\n")
}

/// `tcl validate` — error-severity diagnostics only, fail-fast exit code.
pub fn run_validate(input: &InputArgs, diag: &DiagArgs) -> anyhow::Result<u8> {
    let explicit_dialect = input.dialect_profile()?;
    let documents = read_diagnostic_documents(
        &input.inputs,
        &input.source,
        !input.no_recursive,
        &[],
        input.declared_encoding(),
        explicit_dialect,
    )?;
    let layers = ConfigLayers::new(invocation_layer(&diag.disable, &diag.enable, "diagnostics"));

    let mut errors: Vec<ValidateError> = Vec::new();
    let dialects = diagnostic_dialects(&documents, explicit_dialect);
    let analysed = collect_document_rows(&documents, &dialects, &layers, RowOptions::default())?;
    for (document, rows) in documents.iter().zip(analysed) {
        for r in rows.shown {
            if r.severity == Severity::Error {
                errors.push(ValidateError {
                    file: document.label.clone(),
                    line: r.line,
                    column: r.column,
                    severity: severity_label(r.severity),
                    code: r.code,
                    message: r.message,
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
        eprintln!("validation ok");
        return Ok(0);
    }

    let rendered = errors
        .iter()
        .map(|e| format_line(&e.file, e.line, e.column, e.severity, &e.code, &e.message))
        .collect::<Vec<_>>()
        .join("\n");
    write_text_output(&target, &rendered)?;
    eprintln!("validation failed: {} error(s)", errors.len());
    Ok(1)
}
