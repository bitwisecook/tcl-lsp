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

//! `f5 validate` (alias `lint`) — run BIG-IP best-practice / structural lint
//! rules across one or more configs.
//!
//! The lint engine ([`tcl_bigip::lint`]) is a *sibling* of the query engine:
//! it walks the parsed model directly and reuses the model + iRule walker +
//! event registry, not the query DSL. This verb only owns input loading, the
//! three output formats (`text` / `json` / `sarif`), and the severity-based
//! exit codes.

use std::io::Write as _;
use std::path::Path;

use tcl_bigip::lint::{Finding, SEVERITIES, run_lint};
use tcl_cli_support::{OutputTarget, write_text_output};
use tcl_lsp_core::diagnostic_policy::Reason;

pub(crate) struct SuppressedFinding {
    pub finding: Finding,
    pub reason: Reason,
}

/// Run the lint rules over `inputs` and emit findings in the requested format.
///
/// Returns the process exit code: `2` if any error-severity finding, `1` if
/// any warning, else `0`.
pub fn run_validate(
    inputs: &[std::path::PathBuf],
    category: Option<&str>,
    severity: Option<&str>,
    format: &str,
    output: Option<&Path>,
) -> anyhow::Result<u8> {
    let paths: Vec<String> = inputs
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    // Load inputs via the UCS-aware loader with the default passphrase
    // provider; on I/O error, print `error: {e}` and return 2.
    let opts = tcl_bigip_io::PassphraseOptions {
        explicit: None,
        env_var: tcl_bigip_io::DEFAULT_PASSPHRASE_ENV.to_owned(),
        allow_prompt: true,
        prompt: Some(tcl_cli_support::prompt::read_ucs_passphrase),
    };
    let loaded = match tcl_bigip_io::load_paths(&paths, &opts) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("error: {e}");
            return Ok(2);
        }
    };

    let sources: Vec<(String, &str)> = loaded
        .iter()
        .map(|l| (l.uri.clone(), l.source.as_str()))
        .collect();
    let configs: Vec<(String, &tcl_bigip::parser::BigipConfig)> =
        loaded.iter().map(|l| (l.uri.clone(), &l.config)).collect();

    let mut findings = run_lint(&configs, &sources, category, severity);
    label_extracted_findings(&loaded, &mut findings);

    let output_text = match format {
        "json" => json_report(&findings, None),
        "sarif" => sarif_report(&findings, &[], None, Some("stdin.conf")),
        _ => text_report(&findings, &[]),
    };

    write_text_output(&OutputTarget::from_arg(output), &output_text)?;
    let _ = std::io::stdout().flush();

    let has_error = findings.iter().any(|f| f.severity == "error");
    let has_warning = findings.iter().any(|f| f.severity == "warning");
    if has_error {
        Ok(2)
    } else if has_warning {
        Ok(1)
    } else {
        Ok(0)
    }
}

fn label_extracted_findings(loaded: &[tcl_bigip_io::LoadedConfig], findings: &mut [Finding]) {
    use std::fmt::Write as _;

    let archives: std::collections::HashSet<_> = loaded
        .iter()
        .filter(|input| input.extracted_from_ucs)
        .map(|input| input.uri.as_str())
        .collect();
    for finding in findings {
        if let Some(location) = &finding.location
            && archives.contains(location.uri.as_str())
        {
            let _ = write!(
                finding.message,
                " In the SCF extracted from {}, the range is {}:{} to {}:{} (end exclusive).",
                location.uri,
                location.line,
                location.column,
                location.end_line,
                location.end_column,
            );
            finding.location = None;
        }
    }
}

/// Render the text report, with a trailing newline.
///
/// `pub(crate)` so the `irule lint` verb can reuse the exact same formatter.
pub(crate) fn text_report(findings: &[Finding], suppressed: &[SuppressedFinding]) -> String {
    if findings.is_empty() && suppressed.is_empty() {
        return "validate: no findings\n".to_owned();
    }
    // Per-severity buckets in first-seen order (only used for counts +
    // membership; emission walks SEVERITIES).
    let mut lines: Vec<String> = Vec::new();
    let summary = SEVERITIES
        .iter()
        .filter_map(|sev| {
            let count = findings.iter().filter(|f| f.severity == *sev).count();
            (count > 0).then(|| format!("{sev}={count}"))
        })
        .collect::<Vec<_>>()
        .join(", ");
    lines.push(format!("validate: {} finding(s) {summary}", findings.len()));

    for sev in SEVERITIES {
        let mut bucket: Vec<&Finding> = findings.iter().filter(|f| f.severity == sev).collect();
        bucket.sort_by(|a, b| (&a.rule_id, &a.full_path).cmp(&(&b.rule_id, &b.full_path)));
        for f in bucket {
            lines.push(finding_text(f));
        }
    }
    for row in suppressed {
        lines.push(format!(
            "{} [suppressed: {}]",
            finding_text(&row.finding),
            row.reason
        ));
    }
    lines.join("\n") + "\n"
}

fn finding_text(finding: &Finding) -> String {
    let position = finding
        .location
        .as_ref()
        .map_or_else(String::new, |location| {
            format!("{}:{}:{}: ", location.uri, location.line, location.column)
        });
    format!(
        "  [{}] {}: {position}{}: {}",
        finding.severity, finding.rule_id, finding.full_path, finding.message,
    )
}

/// Render the JSON report as 2-space-indented JSON, in a fixed key order and
/// emitting findings in run order.
///
/// `pub(crate)` so the `irule lint` verb can reuse the exact same formatter.
pub(crate) fn json_report(
    findings: &[Finding],
    suppressed: Option<&[SuppressedFinding]>,
) -> String {
    use std::fmt::Write as _;

    use tcl_bigip::jsonfmt::json_string as q;

    let total = findings.len();
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"summary\": {\n");
    let _ = writeln!(out, "    \"total\": {total},");
    out.push_str("    \"bySeverity\": {\n");
    for (i, sev) in SEVERITIES.iter().enumerate() {
        let count = findings.iter().filter(|f| f.severity == *sev).count();
        let comma = if i + 1 == SEVERITIES.len() { "" } else { "," };
        let _ = writeln!(out, "      {}: {count}{comma}", q(sev));
    }
    out.push_str("    }\n");
    out.push_str("  },\n");

    out.push_str("  \"findings\": ");
    write_json_findings(&mut out, findings.iter().map(|finding| (finding, None)));
    if let Some(suppressed) = suppressed {
        out.push_str(",\n  \"suppressed\": ");
        write_json_findings(
            &mut out,
            suppressed
                .iter()
                .map(|row| (&row.finding, Some(row.reason))),
        );
    }
    out.push_str("\n}\n");
    out
}

fn write_json_findings<'a>(
    out: &mut String,
    findings: impl Iterator<Item = (&'a Finding, Option<Reason>)>,
) {
    use std::fmt::Write as _;

    use tcl_bigip::jsonfmt::json_string as q;

    out.push('[');
    let mut has_rows = false;
    for (f, reason) in findings {
        out.push_str(if has_rows { ",\n" } else { "\n" });
        has_rows = true;
        let _ = write!(
            out,
            "    {{\n      \"ruleId\": {},\n      \"severity\": {},\n      \"category\": {},\n      \"fullPath\": {},\n      \"message\": {}",
            q(&f.rule_id),
            q(f.severity),
            q(f.category.as_str()),
            q(&f.full_path),
            q(&f.message),
        );
        if let Some(location) = &f.location {
            let _ = write!(
                out,
                ",\n      \"source\": {},\n      \"line\": {},\n      \"column\": {},\n      \"endLine\": {},\n      \"endColumn\": {}",
                q(&location.uri),
                location.line,
                location.column,
                location.end_line,
                location.end_column,
            );
        }
        if let Some(reason) = reason {
            let _ = write!(out, ",\n      \"reason\": {}", q(&reason.to_string()));
        }
        out.push_str("\n    }");
    }
    out.push_str(if has_rows { "\n  ]" } else { "]" });
}

/// Render findings with the shared SARIF adapter.
pub(crate) fn sarif_report(
    findings: &[Finding],
    suppressed: &[SuppressedFinding],
    prefix: Option<&str>,
    stdin_name: Option<&str>,
) -> String {
    let cwd = std::env::current_dir().unwrap_or_default();
    let entries = sarif_entries(findings, suppressed, stdin_name, &cwd);
    tcl_cli_support::sarif::render(
        "f5-validate",
        &entries,
        prefix,
        tcl_cli_support::sarif::repository_root(&cwd),
    )
}

pub(crate) fn sarif_entries(
    findings: &[Finding],
    suppressed: &[SuppressedFinding],
    stdin_name: Option<&str>,
    cwd: &Path,
) -> Vec<tcl_cli_support::sarif::ResultEntry> {
    use tcl_cli_support::sarif::{Location, Region, ResultEntry, Suppression};
    findings
        .iter()
        .map(|finding| (finding, None))
        .chain(
            suppressed
                .iter()
                .map(|row| (&row.finding, Some(row.reason))),
        )
        .map(|(finding, reason)| {
            let locations = finding.location.iter().map(|location| {
                let uri = location.uri.as_str();
                let path = if uri == "stdin://input" {
                    stdin_name.unwrap_or("stdin.irule").to_owned()
                } else if let Some(index) = uri.strip_prefix("inline://") {
                    format!("inline-{index}.irule")
                } else {
                    let local =
                        super::query::ucs_uri_to_path(uri).unwrap_or_else(|| uri.to_owned());
                    tcl_cli_support::sarif::input_path(&local, cwd)
                };
                Location {
                    path,
                    region: Some(Region {
                        start_line: location.line,
                        start_column: location.column,
                        end_line: location.end_line,
                        end_column: location.end_column,
                    }),
                }
            });
            ResultEntry {
                rule_id: finding.rule_id.clone(),
                severity: finding.severity.into(),
                message: finding.message.clone(),
                locations: locations.collect(),
                logical_location: finding
                    .location
                    .is_none()
                    .then(|| finding.full_path.clone()),
                suppression: reason.map(|reason| Suppression {
                    in_source: matches!(
                        reason,
                        Reason::FileDirective | Reason::InlineDirective { .. }
                    ),
                    justification: reason.to_string(),
                }),
                fixes: Vec::new(),
            }
        })
        .collect()
}
