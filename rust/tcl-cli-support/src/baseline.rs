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

//! Compare saved lint reports while preserving individual occurrences.
//!
//! Each SARIF location and each native JSON row contributes one occurrence.
//! A saved report cannot recover duplicates that its producer coalesced or
//! omitted. SARIF `note` does not distinguish info from hint, and native Tcl
//! JSON lacks end coordinates; these fields are treated as unknown when
//! matching. Ambiguous changes search a bounded window in input order.

use crate::sarif::{self, ResultEntry};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::Path;

/// One diagnostic occurrence. Coordinates are one-based UTF-16 positions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Occurrence {
    pub rule_id: String,
    pub severity: String,
    pub message: String,
    pub artifact: Option<String>,
    pub logical: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub end_line: Option<u32>,
    pub end_column: Option<u32>,
}

/// A changed occurrence, including the old and new positions.
#[derive(Clone, Debug)]
pub struct Change {
    pub old: Occurrence,
    pub new: Occurrence,
}

/// Differences from a saved report. Unchanged occurrences are omitted.
#[derive(Clone, Debug, Default)]
pub struct Comparison {
    pub added: Vec<Occurrence>,
    pub resolved: Vec<Occurrence>,
    pub changed: Vec<Change>,
}

fn severity(s: &str) -> Result<&'static str, String> {
    match s {
        "error" => Ok("error"),
        "warning" => Ok("warning"),
        "note" | "info" | "suggestion" | "hint" => Ok("note"),
        _ => Err(format!("invalid severity {s:?}")),
    }
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing or invalid {key}"))
}
fn coordinate(v: &Value, key: &str) -> Result<Option<u32>, String> {
    match v.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .map(Some)
            .ok_or_else(|| format!("invalid {key}")),
    }
}

// Decode URI percent escapes before normalising the path and escaping it once.
fn uri_path(path: &str) -> Result<String, String> {
    let mut out = Vec::new();
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("invalid URI escape".into());
            }
            let digit = |b: u8| (b as char).to_digit(16);
            let (Some(a), Some(b)) = (digit(bytes[i + 1]), digit(bytes[i + 2])) else {
                return Err("invalid URI escape".into());
            };
            out.push(u8::try_from(a * 16 + b).expect("two hex digits fit in a byte"));
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "invalid UTF-8 in artifact URI".into())
}
fn normal_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}
fn normalize_uri(uri: &str) -> Result<String, String> {
    Ok(normal_path(&uri_path(uri)?))
}

/// Convert fresh SARIF adapter entries without coalescing occurrences.
#[must_use]
pub fn from_entries(entries: &[ResultEntry], prefix: Option<&str>, root: &Path) -> Vec<Occurrence> {
    let mut rows = Vec::new();
    for entry in entries.iter().filter(|entry| entry.suppression.is_none()) {
        let mut row = Occurrence {
            rule_id: entry.rule_id.clone(),
            severity: entry.severity.clone(),
            message: entry.message.clone(),
            artifact: None,
            logical: entry.logical_location.clone(),
            line: None,
            column: None,
            end_line: None,
            end_column: None,
        };
        if entry.locations.is_empty() {
            rows.push(row);
            continue;
        }
        for location in &entry.locations {
            row.line = None;
            row.column = None;
            row.end_line = None;
            row.end_column = None;
            row.artifact = Some(
                normalize_uri(&sarif::artifact_uri(&location.path, prefix, root))
                    .expect("renderer emits valid URI"),
            );
            if let Some(region) = &location.region {
                row.line = Some(region.start_line);
                row.column = Some(region.start_column);
                row.end_line = Some(region.end_line);
                row.end_column = Some(region.end_column);
            }
            rows.push(row.clone());
        }
    }
    rows
}

/// Parse a SARIF 2.1.0 baseline, rejecting malformed input.
pub fn parse_sarif(text: &str) -> Result<Vec<Occurrence>, String> {
    let report: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    if report.get("version").and_then(Value::as_str) != Some("2.1.0") {
        return Err("expected SARIF 2.1.0".into());
    }
    let runs = report
        .get("runs")
        .and_then(Value::as_array)
        .ok_or("missing SARIF runs")?;
    let mut out = Vec::new();
    for run in runs {
        if run
            .get("columnKind")
            .and_then(Value::as_str)
            .is_some_and(|s| s != "utf16CodeUnits")
        {
            return Err("unsupported SARIF column kind".into());
        }
        let results = run
            .get("results")
            .and_then(Value::as_array)
            .ok_or("missing SARIF results")?;
        for result in results {
            if result
                .get("suppressions")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty())
            {
                continue;
            }
            let rule_id = field(result, "ruleId")?.to_owned();
            let level = severity(field(result, "level")?)?.to_owned();
            let message = field(
                result.get("message").ok_or("missing SARIF message")?,
                "text",
            )?
            .to_owned();
            let locations = result
                .get("locations")
                .and_then(Value::as_array)
                .ok_or("missing SARIF locations")?;
            let logical = locations
                .iter()
                .find_map(|loc| {
                    loc.get("logicalLocations")?
                        .as_array()?
                        .first()?
                        .get("fullyQualifiedName")?
                        .as_str()
                })
                .map(str::to_owned);
            let mut base = Occurrence {
                rule_id,
                severity: level,
                message,
                artifact: None,
                logical,
                line: None,
                column: None,
                end_line: None,
                end_column: None,
            };
            let mut count = 0;
            for location in locations {
                let Some(physical) = location.get("physicalLocation") else {
                    continue;
                };
                let artifact = physical
                    .get("artifactLocation")
                    .ok_or("missing artifact location")?;
                base.artifact = Some(normalize_uri(field(artifact, "uri")?)?);
                if let Some(region) = physical.get("region") {
                    base.line = coordinate(region, "startLine")?;
                    base.column = coordinate(region, "startColumn")?;
                    base.end_line = coordinate(region, "endLine")?;
                    base.end_column = coordinate(region, "endColumn")?;
                    if base.line.is_none() || base.column.is_none() {
                        return Err("incomplete SARIF region".into());
                    }
                } else {
                    base.line = None;
                    base.column = None;
                    base.end_line = None;
                    base.end_column = None;
                }
                out.push(base.clone());
                count += 1;
            }
            if count == 0 {
                out.push(base);
            }
        }
    }
    Ok(out)
}

/// Parse a saved SARIF report or the native Tcl and F5 JSON reports.
/// Native JSON filenames are resolved from the invocation directory, then
/// normalized exactly like the current SARIF adapter's paths.
pub fn parse(
    text: &str,
    cwd: &Path,
    prefix: Option<&str>,
    stdin_name: Option<&str>,
) -> Result<Vec<Occurrence>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    if value.get("version").is_some() {
        return parse_sarif(text);
    }
    let root = sarif::repository_root(cwd);
    let path = |source: &str, default_stdin: &str| -> Result<String, String> {
        let source = if source == "<stdin>" || source == "stdin://input" {
            stdin_name.unwrap_or(default_stdin).to_owned()
        } else if let Some(index) = source.strip_prefix("inline://") {
            format!("inline-{index}.irule")
        } else if let Some(uri) = source.strip_prefix("file://") {
            sarif::input_path(&uri_path(uri)?, cwd)
        } else if source.starts_with('<') {
            source.to_owned()
        } else {
            sarif::input_path(source, cwd)
        };
        normalize_uri(&sarif::artifact_uri(&source, prefix, root))
    };
    let mut rows = Vec::new();
    if let Some(files) = value.as_array() {
        for file in files {
            let artifact = path(field(file, "file")?, "stdin.tcl")?;
            let diagnostics = file
                .get("diagnostics")
                .and_then(Value::as_array)
                .ok_or("missing diagnostics")?;
            for row in diagnostics {
                rows.push(Occurrence {
                    rule_id: field(row, "code")?.into(),
                    severity: {
                        let s = field(row, "severity")?;
                        severity(s)?;
                        s.into()
                    },
                    message: field(row, "message")?.into(),
                    artifact: Some(artifact.clone()),
                    logical: None,
                    line: coordinate(row, "line")?,
                    column: coordinate(row, "column")?,
                    end_line: None,
                    end_column: None,
                });
                let last = rows.last().expect("just pushed");
                if last.line.is_none() || last.column.is_none() {
                    return Err("incomplete diagnostic position".into());
                }
            }
        }
    } else if let Some(findings) = value.get("findings").and_then(Value::as_array) {
        for row in findings {
            let source = row
                .get("source")
                .map(|source| source.as_str().ok_or("invalid source"))
                .transpose()?;
            let line = coordinate(row, "line")?;
            let column = coordinate(row, "column")?;
            if source.is_some() && (line.is_none() || column.is_none()) {
                return Err("incomplete finding position".into());
            }
            rows.push(Occurrence {
                rule_id: field(row, "ruleId")?.into(),
                severity: {
                    let s = field(row, "severity")?;
                    severity(s)?;
                    s.into()
                },
                message: field(row, "message")?.into(),
                artifact: source
                    .map(|source| path(source, "stdin.irule"))
                    .transpose()?,
                logical: if source.is_none() {
                    Some(field(row, "fullPath")?.into())
                } else {
                    None
                },
                line,
                column,
                end_line: coordinate(row, "endLine")?,
                end_column: coordinate(row, "endColumn")?,
            });
        }
    } else {
        return Err("expected SARIF or a Tcl/F5 JSON report".into());
    }
    Ok(rows)
}

type ExactKey = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<u32>,
    Option<u32>,
);
type GroupKey = (String, Option<String>, Option<String>);

fn exact_key(o: &Occurrence) -> ExactKey {
    (
        o.rule_id.clone(),
        severity(&o.severity).unwrap_or("note").into(),
        o.message.clone(),
        o.artifact.clone(),
        o.logical.clone(),
        o.line,
        o.column,
    )
}
fn group_key(o: &Occurrence) -> GroupKey {
    (o.rule_id.clone(), o.artifact.clone(), o.logical.clone())
}
fn incomplete(o: &Occurrence) -> bool {
    o.end_line.is_none() || o.end_column.is_none() || o.severity == "note"
}

fn match_exact(
    old: &[Occurrence],
    new: &[Occurrence],
    used_old: &mut [bool],
    used_new: &mut [bool],
) {
    let mut exact: HashMap<Occurrence, VecDeque<usize>> = HashMap::new();
    for (i, occurrence) in old.iter().enumerate() {
        exact.entry(occurrence.clone()).or_default().push_back(i);
    }
    for (i, occurrence) in new.iter().enumerate() {
        if let Some(index) = exact.get_mut(occurrence).and_then(VecDeque::pop_front) {
            used_old[index] = true;
            used_new[i] = true;
        }
    }
}

fn match_incomplete(
    old: &[Occurrence],
    new: &[Occurrence],
    used_old: &mut [bool],
    used_new: &mut [bool],
) {
    // Legacy JSON reports omit the end coordinates; match these by start
    // and content after all fully specified matches have been consumed.
    let mut all: HashMap<ExactKey, VecDeque<usize>> = HashMap::new();
    let mut partial: HashMap<ExactKey, VecDeque<usize>> = HashMap::new();
    for (i, occurrence) in old.iter().enumerate().filter(|(i, _)| !used_old[*i]) {
        let key = exact_key(occurrence);
        all.entry(key.clone()).or_default().push_back(i);
        if incomplete(occurrence) {
            partial.entry(key).or_default().push_back(i);
        }
    }
    for (i, occurrence) in new.iter().enumerate() {
        if used_new[i] {
            continue;
        }
        let map = if incomplete(occurrence) {
            &mut all
        } else {
            &mut partial
        };
        if let Some(queue) = map.get_mut(&exact_key(occurrence)) {
            while queue.front().is_some_and(|index| used_old[*index]) {
                queue.pop_front();
            }
            let position = queue.iter().take(64).position(|index| {
                let prior = &old[*index];
                !used_old[*index]
                    && (prior.severity == occurrence.severity
                        || prior.severity == "note"
                        || occurrence.severity == "note")
                    && (prior.end_line.is_none()
                        || occurrence.end_line.is_none()
                        || prior.end_line == occurrence.end_line)
                    && (prior.end_column.is_none()
                        || occurrence.end_column.is_none()
                        || prior.end_column == occurrence.end_column)
            });
            if let Some(index) = position.and_then(|position| queue.remove(position)) {
                used_old[index] = true;
                used_new[i] = true;
            }
        }
    }
}

fn classify_remaining(
    old: &[Occurrence],
    new: &[Occurrence],
    used_old: &mut [bool],
    used_new: &[bool],
) -> Comparison {
    let mut groups: HashMap<GroupKey, VecDeque<usize>> = HashMap::new();
    for (i, occurrence) in old.iter().enumerate().filter(|(i, _)| !used_old[*i]) {
        groups
            .entry(group_key(occurrence))
            .or_default()
            .push_back(i);
    }
    let mut result = Comparison::default();
    for (i, occurrence) in new.iter().enumerate() {
        if used_new[i] {
            continue;
        }
        let candidate = groups.get_mut(&group_key(occurrence)).and_then(|queue| {
            // Bound ambiguous matching work, preserving input order on ties.
            let position = queue
                .iter()
                .take(64)
                .enumerate()
                .min_by_key(|(_, index)| {
                    let prior = &old[**index];
                    let same_position =
                        prior.line == occurrence.line && prior.column == occurrence.column;
                    let distance = u64::from(
                        prior
                            .line
                            .unwrap_or(0)
                            .abs_diff(occurrence.line.unwrap_or(0)),
                    ) * 1_000_000
                        + u64::from(
                            prior
                                .column
                                .unwrap_or(0)
                                .abs_diff(occurrence.column.unwrap_or(0)),
                        );
                    (
                        !same_position,
                        prior.message != occurrence.message,
                        prior.severity != occurrence.severity,
                        distance,
                    )
                })
                .map(|(position, _)| position)?;
            queue.remove(position)
        });
        if let Some(index) = candidate {
            used_old[index] = true;
            result.changed.push(Change {
                old: old[index].clone(),
                new: occurrence.clone(),
            });
        } else {
            result.added.push(occurrence.clone());
        }
    }
    result.resolved = old
        .iter()
        .enumerate()
        .filter(|(i, _)| !used_old[*i])
        .map(|(_, occurrence)| occurrence.clone())
        .collect();
    result
}

/// Match exact occurrences first, then same-rule, same-source candidates.
#[must_use]
pub fn compare(old: &[Occurrence], new: &[Occurrence]) -> Comparison {
    let mut used_old = vec![false; old.len()];
    let mut used_new = vec![false; new.len()];
    match_exact(old, new, &mut used_old, &mut used_new);
    match_incomplete(old, new, &mut used_old, &mut used_new);
    classify_remaining(old, new, &mut used_old, &used_new)
}

fn occurrence_json(o: &Occurrence) -> Value {
    json!({"ruleId": o.rule_id, "severity": o.severity, "message": o.message, "artifact": o.artifact, "logicalLocation": o.logical, "line": o.line, "column": o.column, "endLine": o.end_line, "endColumn": o.end_column})
}
/// Render a comparison as a JSON object or human-readable lines.
#[must_use]
pub fn render(comparison: &Comparison, json_output: bool) -> String {
    if json_output {
        let report = json!({"added": comparison.added.iter().map(occurrence_json).collect::<Vec<_>>(), "resolved": comparison.resolved.iter().map(occurrence_json).collect::<Vec<_>>(), "changed": comparison.changed.iter().map(|c| json!({"old": occurrence_json(&c.old), "new": occurrence_json(&c.new)})).collect::<Vec<_>>()});
        return format!(
            "{}\n",
            serde_json::to_string_pretty(&report).expect("comparison serializes")
        );
    }
    let describe = |o: &Occurrence| {
        format!(
            "{}:{}:{}: {} {} {}",
            o.artifact
                .as_deref()
                .or(o.logical.as_deref())
                .unwrap_or("<unknown>"),
            o.line.map_or("-".into(), |v| v.to_string()),
            o.column.map_or("-".into(), |v| v.to_string()),
            o.severity,
            o.rule_id,
            o.message
        )
    };
    let mut lines = Vec::new();
    for o in &comparison.added {
        lines.push(format!("added: {}", describe(o)));
    }
    for o in &comparison.resolved {
        lines.push(format!("resolved: {}", describe(o)));
    }
    for c in &comparison.changed {
        lines.push(format!(
            "changed: {} -> {}",
            describe(&c.old),
            describe(&c.new)
        ));
    }
    if lines.is_empty() {
        lines.push("no baseline changes".into());
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    fn occurrence(line: u32) -> Occurrence {
        Occurrence {
            rule_id: "W210".into(),
            severity: "warning".into(),
            message: "m".into(),
            artifact: Some("src/a.tcl".into()),
            logical: None,
            line: Some(line),
            column: Some(1),
            end_line: Some(line),
            end_column: Some(3),
        }
    }
    #[test]
    fn exact_matches_precede_changes_and_keep_multiplicity() {
        let old = vec![occurrence(1), occurrence(2), occurrence(2)];
        let new = vec![occurrence(2), occurrence(3), occurrence(2), occurrence(4)];
        let comparison = compare(&old, &new);
        assert_eq!(comparison.changed.len(), 1);
        assert_eq!(comparison.changed[0].old.line, Some(1));
        assert_eq!(comparison.changed[0].new.line, Some(3));
        assert_eq!(comparison.added.len(), 1);
        assert_eq!(comparison.resolved.len(), 0);
    }
    #[test]
    fn accepts_existing_json_and_unknown_endpoints() {
        let input = r#"[{"file":"src/a.tcl","diagnostics":[{"line":1,"column":1,"code":"W210","severity":"warning","message":"m"}]}]"#;
        let old = parse(input, Path::new("/repo"), None, None).unwrap();
        assert_eq!(old[0].artifact.as_deref(), Some("src/a.tcl"));
        assert!(compare(&old, &[occurrence(1)]).changed.is_empty());
    }
    #[test]
    fn known_severity_changes_are_reported_with_missing_endpoints() {
        let mut old = occurrence(1);
        old.severity = "info".into();
        old.end_line = None;
        old.end_column = None;
        let mut new = occurrence(1);
        new.severity = "hint".into();
        assert_eq!(compare(&[old.clone()], &[new.clone()]).changed.len(), 1);
        old.severity = "note".into();
        assert!(compare(&[old], &[new]).changed.is_empty());
    }
    #[test]
    fn sarif_flattens_locations_and_rejects_malformed_input() {
        let input = r#"{"version":"2.1.0","runs":[{"results":[{"ruleId":"W210","level":"warning","message":{"text":"m"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"src/a%20b.tcl"},"region":{"startLine":1,"startColumn":1}}},{"physicalLocation":{"artifactLocation":{"uri":"src/a%20b.tcl"},"region":{"startLine":2,"startColumn":1}}}]}]}]}"#;
        let old = parse_sarif(input).unwrap();
        assert_eq!(old.len(), 2);
        assert_eq!(old[0].artifact.as_deref(), Some("src/a b.tcl"));
        assert!(parse_sarif("{}").is_err());
        assert!(parse_sarif(&input.replace("%20", "%XX")).is_err());
    }
}
