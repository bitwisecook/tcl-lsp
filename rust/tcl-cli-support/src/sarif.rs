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

//! Shared SARIF 2.1.0 rendering for CLI diagnostics.
//!
//! Locations use one-based lines and UTF-16 columns with an exclusive end.

use std::collections::HashMap;
use std::path::{Component, Path};

use serde_json::{Value, json};

/// A source region in SARIF's one-based coordinates.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Region {
    pub start_line: u32,
    pub start_column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

impl Region {
    /// The start position, for sorting.
    #[must_use]
    pub const fn start(&self) -> (u32, u32) {
        (self.start_line, self.start_column)
    }
}

/// An occurrence of a finding in an input artifact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub path: String,
    pub region: Option<Region>,
}

/// An actual policy suppression attached to a computed finding.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Suppression {
    pub in_source: bool,
    pub justification: String,
}

/// A suggested replacement in the finding's first source artifact.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResultFix {
    pub description: String,
    pub region: Region,
    pub new_text: String,
}

/// A computed diagnostic, potentially with multiple source occurrences.
#[derive(Clone, Debug)]
pub struct ResultEntry {
    pub rule_id: String,
    pub severity: String,
    pub message: String,
    pub locations: Vec<Location>,
    /// An object reported without a source location.
    pub logical_location: Option<String>,
    pub suppression: Option<Suppression>,
    pub fixes: Vec<ResultFix>,
}

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "error" => 3,
        "warning" => 2,
        "info" | "suggestion" => 1,
        _ => 0,
    }
}

fn level(severity: &str) -> &'static str {
    match severity {
        "error" => "error",
        "warning" => "warning",
        _ => "note",
    }
}

/// Find the enclosing repository, falling back to the invocation directory.
#[must_use]
pub fn repository_root(cwd: &Path) -> &Path {
    cwd.ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(cwd)
}

/// Resolve an input filename against the invocation directory without touching disk.
#[must_use]
pub fn input_path(path: &str, cwd: &Path) -> String {
    let path = Path::new(path);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let mut normalized = std::path::PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized.to_string_lossy().into_owned()
}

/// Form an escaped, slash-separated URI relative to the working directory.
/// A prefix, when supplied, is prepended to the artifact path before escaping.
#[must_use]
pub fn artifact_uri(path: &str, prefix: Option<&str>, cwd: &Path) -> String {
    let path_obj = Path::new(path);
    let relative_owned;
    let relative = if path_obj.is_absolute() {
        if let Ok(relative) = path_obj.strip_prefix(cwd) {
            relative
        } else {
            let path_parts: Vec<_> = path_obj.components().collect();
            let cwd_parts: Vec<_> = cwd.components().collect();
            let common = path_parts
                .iter()
                .zip(&cwd_parts)
                .take_while(|(a, b)| a == b)
                .count();
            relative_owned = std::iter::repeat_n(
                Component::ParentDir.as_os_str().to_owned(),
                cwd_parts.len() - common,
            )
            .chain(
                path_parts[common..]
                    .iter()
                    .map(|part| part.as_os_str().to_owned()),
            )
            .collect::<std::path::PathBuf>();
            &relative_owned
        }
    } else {
        path_obj
    };
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::ParentDir => parts.push("..".to_owned()),
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    let path = parts.join("/");
    let joined = match prefix.filter(|p| !p.is_empty()) {
        Some(prefix) => format!("{}/{}", prefix.trim_end_matches('/'), path),
        None => path,
    };
    let mut uri = String::new();
    for byte in joined.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            uri.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

fn region_json(region: &Region) -> Value {
    json!({
        "startLine": region.start_line, "startColumn": region.start_column,
        "endLine": region.end_line, "endColumn": region.end_column
    })
}

fn fixes_json(fixes: &[ResultFix], uri: &str) -> Value {
    Value::Array(
        fixes
            .iter()
            .map(|fix| {
                json!({
                    "description": {"text": fix.description},
                    "artifactChanges": [{
                        "artifactLocation": {"uri": uri},
                        "replacements": [{
                            "deletedRegion": region_json(&fix.region),
                            "insertedContent": {"text": fix.new_text}
                        }]
                    }]
                })
            })
            .collect(),
    )
}

/// Render findings as SARIF, merging identical findings while retaining each
/// distinct location. Keep different replacements on the same line distinct.
#[must_use]
pub fn render(
    tool_name: &str,
    entries: &[ResultEntry],
    prefix: Option<&str>,
    cwd: &Path,
) -> String {
    let mut rules = Vec::new();
    let mut rule_indices = HashMap::new();
    let mut merged: Vec<ResultEntry> = Vec::new();
    let mut result_indices = HashMap::new();
    for entry in entries {
        if !rule_indices.contains_key(&entry.rule_id) {
            rule_indices.insert(entry.rule_id.clone(), rules.len());
            rules.push(json!({
                "id": entry.rule_id,
                "shortDescription": { "text": entry.rule_id },
                "defaultConfiguration": { "level": level(&entry.severity) }
            }));
        }
        let source = entry.locations.first().map(|location| {
            (
                location.path.clone(),
                location.region.as_ref().map(|region| region.start_line),
            )
        });
        let key = (
            entry.rule_id.clone(),
            entry.message.clone(),
            entry.suppression.clone(),
            entry.logical_location.clone(),
            source,
            entry.fixes.clone(),
        );
        if let Some(&index) = result_indices.get(&key) {
            let existing: &mut ResultEntry = &mut merged[index];
            if severity_rank(&entry.severity) > severity_rank(&existing.severity) {
                existing.severity.clone_from(&entry.severity);
            }
            for location in &entry.locations {
                if !existing.locations.contains(location) {
                    existing.locations.push(location.clone());
                }
            }
        } else {
            result_indices.insert(key, merged.len());
            merged.push(entry.clone());
        }
    }
    for entry in &merged {
        let rule = &mut rules[rule_indices[&entry.rule_id]];
        let previous = rule["defaultConfiguration"]["level"]
            .as_str()
            .unwrap_or("note");
        if severity_rank(&entry.severity) > severity_rank(previous) {
            rule["defaultConfiguration"]["level"] = json!(level(&entry.severity));
        }
    }
    let results: Vec<Value> = merged.iter().map(|entry| {
        let mut locations: Vec<Value> = entry.locations.iter().map(|location| {
            let mut physical = json!({"artifactLocation": {"uri": artifact_uri(&location.path, prefix, cwd)}});
            if let Some(region) = &location.region {
                physical["region"] = region_json(region);
            }
            json!({"physicalLocation": physical})
        }).collect();
        if let Some(name) = &entry.logical_location {
            locations.push(json!({"logicalLocations": [{"fullyQualifiedName": name}]}));
        }
        let mut result = json!({
            "ruleId": entry.rule_id, "level": level(&entry.severity),
            "message": {"text": entry.message}, "locations": locations
        });
        if let Some(suppression) = &entry.suppression {
            result["suppressions"] = json!([{
                "kind": if suppression.in_source { "inSource" } else { "external" },
                "justification": suppression.justification
            }]);
        } else if let Some(location) = entry.locations.first()
            && !entry.fixes.is_empty()
        {
            let uri = artifact_uri(&location.path, prefix, cwd);
            result["fixes"] = fixes_json(&entry.fixes, &uri);
        }
        result
    }).collect();
    let report = json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {"driver": {"name": tool_name, "rules": rules}},
            "columnKind": "utf16CodeUnits",
            "results": results
        }]
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&report).expect("SARIF values serialize")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_relative_escaped_and_normalized() {
        let cwd = Path::new("/repo/sub");
        let source = input_path("../space name.tcl", cwd);
        assert_eq!(
            artifact_uri(&source, None, Path::new("/repo")),
            "space%20name.tcl"
        );
        assert_eq!(
            artifact_uri("/outside/a.tcl", None, Path::new("/repo")),
            "../outside/a.tcl"
        );
        assert_eq!(
            artifact_uri("named input.tcl", Some("src"), Path::new("/repo")),
            "src/named%20input.tcl"
        );
    }

    #[test]
    fn merges_occurrences_and_preserves_suppression() {
        let location = |line| Location {
            path: "/repo/src/a b.tcl".into(),
            region: Some(Region {
                start_line: line,
                start_column: 2,
                end_line: line,
                end_column: 5,
            }),
        };
        let entry = |line, suppression| ResultEntry {
            rule_id: "W123".into(),
            severity: "warning".into(),
            message: "message".into(),
            locations: vec![location(line)],
            logical_location: None,
            suppression,
            fixes: Vec::new(),
        };
        let mut second = entry(1, None);
        let region = second.locations[0].region.as_mut().unwrap();
        region.start_column = 7;
        region.end_column = 9;
        second.severity = "error".into();
        let rows = vec![
            entry(1, None),
            second,
            entry(
                3,
                Some(Suppression {
                    in_source: true,
                    justification: "reason".into(),
                }),
            ),
        ];
        let report: Value =
            serde_json::from_str(&render("tcl", &rows, Some("project"), Path::new("/repo")))
                .unwrap();
        let results = report["runs"][0]["results"].as_array().unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0]["locations"].as_array().unwrap().len(), 2);
        assert_eq!(
            results[0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            "project/src/a%20b.tcl"
        );
        assert_eq!(
            results[0]["locations"][1]["physicalLocation"]["region"]["endColumn"],
            9
        );
        assert_eq!(results[0]["level"], "error");
        assert_eq!(results[1]["suppressions"][0]["kind"], "inSource");
    }
}
