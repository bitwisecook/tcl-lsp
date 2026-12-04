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

use std::collections::HashSet;

use serde::Serialize;
use tcl_cli_support::diagnostics::{StandaloneDocument, standalone_findings};
use tcl_cli_support::{InputDocument, OutputTarget, registry_for_dialect, write_text_output};
use tcl_compiler::analyser::Severity;
use tcl_compiler::unit_scope::CallSiteEvidence;
use tcl_ide_diagnostics::diagnostic_policy::{Directives, Policy, PolicyBuilder, Reason, Report};
use tcl_ide_diagnostics::diagnostic_report::{
    DocumentSource, SourcePass, document_report_with_sources,
};
use tcl_ide_diagnostics::source_style::DEFAULT_LINE_LENGTH;
use tcl_lexer::LineIndex;

use crate::cli::{DiagArgs, InputArgs, ReportArgs};
use crate::commands::policy::{ConfigLayers, invocation_layer};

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

fn is_problem(severity: Severity) -> bool {
    matches!(severity, Severity::Error | Severity::Warning)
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
    line: u32,
    column: u32,
    severity: Severity,
    code: String,
    message: String,
    data: Option<serde_json::Value>,
}

/// One `--show-suppressed` row: a suppressed finding (positioned, the
/// producer's own severity and message), a declared gap (no position,
/// severity or message), or a producer the verb did not run (no position or
/// severity, the producer's sentence as the message, and its codes).
struct HiddenRow {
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
    analysis_context_unavailable: Option<serde_json::Value>,
    shown: Vec<Row>,
    hidden: Vec<HiddenRow>,
}

/// Cross-file call-site evidence across every input document, plus the
/// project-wide procedure-name set the scan resolved against.
///
/// `tcl diag a.tcl b.tcl` is a multi-file compilation just as much as the
/// editor's workspace is: without this, `a.tcl` would fold a parameter that
/// `b.tcl` calls with a different literal.  `None` for a single input — one
/// file is not a project, and asserting a closed world from it would be
/// wrong.
fn cross_file_call_site_evidence(
    documents: &[InputDocument],
    dialect_override: Option<&'static tcl_dialect::DialectProfile>,
) -> Option<CallSiteEvidence> {
    if documents.len() < 2 {
        return None;
    }
    let mut known: HashSet<String> = HashSet::new();
    for document in documents {
        let dialect = document.effective_dialect(dialect_override);
        known.extend(document_proc_names(document, dialect));
    }
    // Naming several files on one command line asserts they are one program,
    // so an unenumerable dispatch in any of them may reach any of their
    // procedures.  The editor derives the same bound from the `source` graph
    // (`tcl_lsp_db::file_dispatch_reach`); here the user has stated it.
    let mut reach: Vec<String> = known.iter().cloned().collect();
    reach.sort();
    let mut merged = CallSiteEvidence::default();
    for document in documents {
        let dialect = document.effective_dialect(dialect_override);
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
        merged.merge_from(&tcl_compiler::unit_scope::scan_source_call_sites(
            &source,
            registry_for_dialect(dialect.name).facts(),
            Some(&declared),
            dialect,
            &known,
            &reach,
        ));
    }
    Some(merged)
}

/// The qualified names of every procedure `document` declares, from the same
/// [`tcl_compiler::signature_scan`] the analyser and the LSP index use.
/// The fresh complete-document ingress selects the actual file grammar.
fn document_proc_names(
    document: &InputDocument,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<String> {
    tcl_compiler::signature_scan::extract_signatures(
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
/// `layers` and its own directives. The same producer set and the same
/// policy step the server's publish paths take, so the CLI and the editor
/// report the same set. Optimiser `O1xx` rewrites are the domain of the
/// `optimise` verb — see [`diag_policy`]. Rows come back in a deterministic
/// `(line, column, code)` order.
fn collect_rows(
    document: &InputDocument,
    dialect: &'static tcl_dialect::DialectProfile,
    layers: &ConfigLayers,
    external_call_sites: Option<&CallSiteEvidence>,
) -> DocumentRows {
    // The *analysis* form of the document, not the bytes on disk — see
    // `InputDocument::analysis_source`. `LineIndex` is built over it too:
    // `LineIndex::new(normalise_lone_cr(t))` is byte-identical to
    // `LineIndex::new_lsp(t)`, so the lexer's line model and the client's
    // coincide, and a span from either text resolves to the same position.
    let source = document.analysis_source();
    let source = source.as_ref();
    let line_index = LineIndex::new(source);
    let base = layers
        .builder_for(document.path.as_deref())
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
        let policy = diag_policy(base.directives(Directives::scan(&document.source, dialect)));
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
        return document_rows_of(&report, source, &line_index);
    }

    // The analyser's production-time skip: the codes the policy hides by a
    // configuration layer or the default-off seed, which it need not compute
    // (`docs/design/compiler/diagnostic-policy.md` § What the producers
    // leave to the policy)
    // — the same seeded set the editor's `file_analysis` passes. Declared to
    // the report below with the codes the analyser's own file-directive fold
    // skips, so a gap is explained rather than read as clean.
    let skip = diag_policy(base.clone()).production_skip();

    // The analyser and the compiler checks — the same `run_all_checks` set
    // the server lifts via `compiler_check_diagnostics` — over one unit built
    // with the cross-file evidence the caller gathered: the producer run the
    // MCP diagnostics tools share. Built once per document; `diag` is a batch
    // verb, not latency-sensitive.
    let registry = registry_for_dialect(dialect.name);
    let file_path = document.path.as_deref().map(|p| p.display().to_string());
    let standalone = standalone_findings(
        &StandaloneDocument {
            source,
            file_path: file_path.as_deref(),
            dialect,
            registry: registry.facts(),
            pack_overlay: tcl_cli_support::spec_pack_key(dialect.name),
            external_call_sites,
            script_encoding: document.decode.encoding,
        },
        &skip,
    );
    let policy =
        diag_policy(base.directives(Directives::from_analysis(&standalone.analysis, source)));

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
    document_rows_of(&report, source, &line_index)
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
fn rows_of(report: &Report, source: &str, line_index: &LineIndex) -> Vec<Row> {
    let mut rows: Vec<Row> = report
        .shown()
        .map(|shown| {
            let pos = line_index.position_at_utf16(shown.finding.span.start(), source);
            Row {
                line: pos.line + 1,
                column: pos.character.get() + 1,
                severity: shown.severity,
                code: shown.finding.code.to_string(),
                message: shown.finding.message.clone(),
                data: shown.finding.structured_data(),
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        (a.line, a.column, a.code.as_str()).cmp(&(b.line, b.column, b.code.as_str()))
    });
    rows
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
            HiddenRow {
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
fn document_rows_of(report: &Report, source: &str, line_index: &LineIndex) -> DocumentRows {
    DocumentRows {
        analysis_context_unavailable: report.analysis_context_status_data(),
        shown: rows_of(report, source, line_index),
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

/// `tcl diag` / `tcl lint` — report every diagnostic across all inputs.
pub fn run_diag(input: &InputArgs, diag: &DiagArgs, report: &ReportArgs) -> anyhow::Result<u8> {
    let documents = input.read_documents()?;
    let layers = ConfigLayers::new(invocation_layer(&diag.disable, &diag.enable, "diagnostics"));

    let mut files: Vec<FileReport> = Vec::with_capacity(documents.len());
    let mut problem_count = 0usize;
    let mut diagnostic_count = 0usize;
    let mut suppressed_count = 0usize;

    let explicit_dialect = input.dialect_profile()?;
    let evidence = cross_file_call_site_evidence(&documents, explicit_dialect);
    for document in &documents {
        let dialect = document.effective_dialect(explicit_dialect);
        let declared = document_proc_names(document, dialect);
        let slice = evidence
            .as_ref()
            .map(|all| all.slice_for(declared.iter().map(String::as_str)));
        let rows = collect_rows(document, dialect, &layers, slice.as_ref());
        let mut items = Vec::with_capacity(rows.shown.len());
        for r in rows.shown {
            diagnostic_count += 1;
            if is_problem(r.severity) {
                problem_count += 1;
            }
            items.push(DiagItem {
                line: r.line,
                column: r.column,
                severity: severity_label(r.severity),
                code: r.code,
                message: r.message,
                data: r.data,
            });
        }
        // `hidden` is always collected (`collect_rows` decides nothing); only
        // the flag decides whether this run renders it — a gap row no
        // finding carries is the CLI's answer to "why is this not firing".
        let suppressed = if report.show_suppressed {
            suppressed_count += rows.hidden.len();
            Some(
                rows.hidden
                    .into_iter()
                    .map(|h| {
                        let (producer, codes) = h.not_run.unzip();
                        SuppressedItem {
                            line: h.line,
                            column: h.column,
                            severity: h.severity.map(severity_label),
                            code: h.code,
                            producer,
                            codes,
                            message: h.message,
                            reason: h.reason,
                        }
                    })
                    .collect(),
            )
        } else {
            None
        };
        if rows.analysis_context_unavailable.is_some() {
            problem_count += 1;
        }
        files.push(FileReport {
            analysis_context_unavailable: rows.analysis_context_unavailable,
            file: document.label.clone(),
            diagnostics: items,
            suppressed,
        });
    }

    // Honour the shared `-o/--output FILE` flag (default stdout) like every
    // other verb, rather than always printing to stdout (issue 196).
    let target = OutputTarget::from_arg(input.output.as_deref());
    let rendered = if diag.json {
        tcl_cli_support::ensure_ascii(&serde_json::to_string_pretty(&files)?)
    } else {
        let mut lines: Vec<String> = Vec::new();
        for item in &files {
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
        if diagnostic_count == 0 && suppressed_count == 0 && problem_count == 0 {
            lines.push("no diagnostics".to_owned());
        }
        lines.join("\n")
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
    Ok(u8::from(problem_count > 0))
}

/// `tcl validate` — error-severity diagnostics only, fail-fast exit code.
pub fn run_validate(input: &InputArgs, diag: &DiagArgs) -> anyhow::Result<u8> {
    let documents = input.read_documents()?;
    let layers = ConfigLayers::new(invocation_layer(&diag.disable, &diag.enable, "diagnostics"));

    let mut errors: Vec<ValidateError> = Vec::new();
    let explicit_dialect = input.dialect_profile()?;
    let evidence = cross_file_call_site_evidence(&documents, explicit_dialect);
    for document in &documents {
        let dialect = document.effective_dialect(explicit_dialect);
        let declared = document_proc_names(document, dialect);
        let slice = evidence
            .as_ref()
            .map(|all| all.slice_for(declared.iter().map(String::as_str)));
        let rows = collect_rows(document, dialect, &layers, slice.as_ref());
        if let Some(status) = rows.analysis_context_unavailable {
            anyhow::bail!("analysis input unavailable: {status}");
        }
        for r in rows.shown {
            if r.severity == Severity::Error {
                errors.push(ValidateError {
                    file: document.label.clone(),
                    line: r.line,
                    column: r.column,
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
        let rows = rows_of(&report, &source, &LineIndex::new_lsp(&source));
        assert_eq!(rows.len(), fixtures.len());
        for row in rows {
            let item = DiagItem {
                line: row.line,
                column: row.column,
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
