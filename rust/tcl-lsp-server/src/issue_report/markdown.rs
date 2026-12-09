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

//! The bundle as Markdown that pastes into an issue: a short summary, one
//! fenced block per section, and the whole bundle as the final `json` block.
//!
//! Everything here is rendered from the bundle alone, so a replay can render
//! a bundle it has only read back.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use serde_json::Value;

/// The heading of the section holding the machine-readable bundle.
const BUNDLE_HEADING: &str = "## Bundle";

/// Render `bundle` (already redacted and canonical) as the report file.
pub(super) fn render(bundle: &Value) -> String {
    let mut out = String::from("# tcl-lsp issue report\n\n");
    summary(&mut out, bundle);
    let _ = writeln!(out, "\n> {}\n", super::PRIVACY_NOTICE);

    out.push_str("## Environment\n\n");
    out.push_str(&fenced("text", &environment(bundle)));

    out.push_str("\n## Settings\n\n");
    out.push_str(&fenced("json", &pretty(&bundle["settings"]["effective"])));
    for file in array(&bundle["settings"]["files"]) {
        let name = match (str_of(&file["layer"]), str_of(&file["path"])) {
            ("project", path) if !path.is_empty() => path.to_owned(),
            (layer, _) => format!("config.ini ({layer})"),
        };
        let _ = writeln!(out, "\n`{name}`\n");
        out.push_str(&fenced("ini", str_of(&file["ini"])));
    }

    if let Some(index) = bundle.get("index") {
        out.push_str("\n## Saved index\n\n");
        out.push_str(&fenced("json", &pretty(index)));
    }

    out.push_str("\n## Load tree\n\n");
    out.push_str(&fenced("text", &tree(&bundle["loadTree"])));

    out.push_str("\n## Files\n");
    files(&mut out, &bundle["loadTree"]);

    if !bundle["minimized"].is_null() {
        out.push_str("\n## Minimised\n\n");
        out.push_str(&fenced("json", &pretty(&bundle["minimized"])));
    }

    out.push_str("\n## Outputs\n");
    let outputs = &bundle["outputs"];
    for (key, title) in [
        ("diagnostics", "Diagnostics"),
        ("codeLenses", "Code lenses"),
        ("references", "References"),
        ("definition", "Definition"),
        ("hover", "Hover"),
    ] {
        if let Some(value) = outputs.get(key) {
            let _ = writeln!(out, "\n### {title}\n");
            out.push_str(&fenced("json", &pretty(value)));
        }
    }

    let _ = writeln!(out, "\n{BUNDLE_HEADING}\n");
    out.push_str(&fenced("json", &pretty(bundle)));
    out
}

/// The bundle a report file carries: the `json` block under its bundle
/// heading, or the whole text when it is the bundle's JSON itself.
#[must_use]
pub fn bundle_from_markdown(text: &str) -> Option<Value> {
    if text.trim_start().starts_with('{') {
        return serde_json::from_str(text).ok();
    }
    // The last heading: a source file shown above it may hold the same line,
    // and the bundle's own JSON cannot (its strings escape their newlines).
    let all: Vec<&str> = text.lines().collect();
    let heading = all
        .iter()
        .rposition(|line| line.trim_end() == BUNDLE_HEADING)?;
    let mut lines = all[heading + 1..].iter().copied();
    let opening = lines.by_ref().find(|line| line.starts_with("```"))?;
    let fence: String = opening.chars().take_while(|c| *c == '`').collect();
    if opening[fence.len()..].trim() != "json" {
        return None;
    }
    let mut body = String::new();
    for line in lines {
        if line.trim_end() == fence {
            return serde_json::from_str(&body).ok();
        }
        body.push_str(line);
        body.push('\n');
    }
    None
}

fn summary(out: &mut String, bundle: &Value) {
    let request = &bundle["request"];
    let mut file = format!("`{}`", str_of(&request["file"]));
    if let Some(position) = request["position"].as_object() {
        let line = position.get("line").and_then(Value::as_u64).unwrap_or(0) + 1;
        let column = position
            .get("character")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            + 1;
        let _ = write!(file, " at {line}:{column}");
    }
    let _ = writeln!(out, "- **File:** {file}");
    let tool = &bundle["tclLsp"];
    let _ = writeln!(
        out,
        "- **tcl-lsp:** `{}` (`{}` build)",
        str_of(&tool["version"]),
        str_of(&tool["profile"])
    );
    let dialect = &bundle["environment"]["dialect"];
    let _ = writeln!(
        out,
        "- **Dialect:** `{}`, chosen by **{}**: {}",
        str_of(&dialect["dialect"]),
        str_of(&dialect["tier"]),
        str_of(&dialect["evidence"])
    );

    let tree = &bundle["loadTree"];
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for node in array(&tree["nodes"]) {
        *kinds.entry(str_of(&node["kind"])).or_default() += 1;
    }
    let total: usize = kinds.values().sum();
    let breakdown: Vec<String> = kinds
        .iter()
        .map(|(kind, count)| format!("{count} {kind}"))
        .collect();
    let unresolved = array(&tree["edges"])
        .iter()
        .filter(|edge| str_of(&edge["outcome"]) == "unresolved")
        .count();
    let _ = writeln!(
        out,
        "- **Load tree:** {total} file{} ({}), {unresolved} unresolved",
        plural(total),
        breakdown.join(", ")
    );

    let diagnostics = array(&bundle["outputs"]["diagnostics"]);
    let mut codes: BTreeMap<String, usize> = BTreeMap::new();
    for diagnostic in diagnostics {
        let code = match &diagnostic["code"] {
            Value::String(code) => code.clone(),
            Value::Number(code) => code.to_string(),
            _ => "?".to_owned(),
        };
        *codes.entry(code).or_default() += 1;
    }
    let listed: Vec<String> = codes
        .iter()
        .map(|(code, count)| format!("`{code}` ×{count}"))
        .collect();
    let _ = writeln!(
        out,
        "- **Diagnostics:** {}{}",
        diagnostics.len(),
        if listed.is_empty() {
            String::new()
        } else {
            format!(" ({})", listed.join(", "))
        }
    );
    if let Some(minimized) = bundle["minimized"].as_object() {
        let _ = writeln!(
            out,
            "- **Minimised for:** `{}` ({} → {} lines)",
            minimized.get("code").map_or("", str_of),
            minimized
                .get("originalLines")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            minimized
                .get("reducedLines")
                .and_then(Value::as_u64)
                .unwrap_or(0)
        );
    }
    let _ = writeln!(out, "- **Generated:** {}", str_of(&bundle["generatedAt"]));
}

fn environment(bundle: &Value) -> String {
    let env = &bundle["environment"];
    let dialect = &env["dialect"];
    let mut out = String::new();
    let row = |out: &mut String, label: &str, value: &str| {
        let _ = writeln!(out, "{label:<14}{value}");
    };
    let mut name = str_of(&dialect["dialect"]).to_owned();
    if let Some(definition) = env["environment"].as_object() {
        let _ = write!(
            name,
            " ({}, {}, {})",
            definition.get("displayName").map_or("", str_of),
            definition.get("kind").map_or("", str_of),
            definition.get("provenance").map_or("", str_of)
        );
    }
    row(&mut out, "dialect", &name);
    if let Some(in_use) = dialect["inUse"].as_str() {
        row(&mut out, "analysed as", in_use);
    }
    row(
        &mut out,
        "tier",
        &format!(
            "{}: {}",
            str_of(&dialect["tier"]),
            str_of(&dialect["evidence"])
        ),
    );
    let checked: Vec<String> = array(&dialect["checked"])
        .iter()
        .map(|step| {
            let tier = str_of(&step["tier"]);
            if step["chose"].as_bool() == Some(true) {
                format!("{tier} (chose)")
            } else {
                tier.to_owned()
            }
        })
        .collect();
    row(&mut out, "checked", &checked.join(" → "));
    row(&mut out, "languageId", str_of(&dialect["languageId"]));
    list_rows(
        &mut out,
        "auto_path",
        array(&env["autoPath"]).iter().map(|d| str_of(d).to_owned()),
    );
    list_rows(
        &mut out,
        "installations",
        array(&env["tclInstallations"])
            .iter()
            .map(|i| format!("{} {}", str_of(&i["version"]), str_of(&i["tclLibrary"]))),
    );
    list_rows(
        &mut out,
        "spec packs",
        array(&env["specPacks"])
            .iter()
            .map(|p| format!("{} ({})", str_of(&p["name"]), str_of(&p["tier"]))),
    );
    out
}

fn list_rows(out: &mut String, label: &str, values: impl Iterator<Item = String>) {
    let values: Vec<String> = values.collect();
    if values.is_empty() {
        let _ = writeln!(out, "{label:<14}(none)");
    }
    for (i, value) in values.iter().enumerate() {
        let label = if i == 0 { label } else { "" };
        let _ = writeln!(out, "{label:<14}{value}");
    }
}

/// The load tree as indented text: each file, then the edges it holds,
/// with a file read for the first time indented beneath the edge that read
/// it.
fn tree(load_tree: &Value) -> String {
    let nodes = array(&load_tree["nodes"]);
    let by_id: HashMap<u64, &Value> = nodes
        .iter()
        .filter_map(|node| Some((node["id"].as_u64()?, node)))
        .collect();
    let mut children: HashMap<u64, Vec<&Value>> = HashMap::new();
    for edge in array(&load_tree["edges"]) {
        if let Some(from) = edge["from"].as_u64() {
            children.entry(from).or_default().push(edge);
        }
    }
    let mut out = String::new();
    let Some(first) = by_id.get(&0) else {
        return out;
    };
    let _ = writeln!(out, "{}", str_of(&first["path"]));
    let mut shown: HashSet<u64> = HashSet::from([0]);
    walk(&mut out, 0, 1, &children, &by_id, &mut shown);
    if load_tree["truncated"].as_bool() == Some(true) {
        out.push_str("… stopped: too many files\n");
    }
    out
}

fn walk(
    out: &mut String,
    node: u64,
    depth: usize,
    children: &HashMap<u64, Vec<&Value>>,
    by_id: &HashMap<u64, &Value>,
    shown: &mut HashSet<u64>,
) {
    for edge in children.get(&node).map_or_default(Vec::as_slice) {
        let _ = writeln!(out, "{}{}", "  ".repeat(depth), edge_line(edge, by_id));
        let Some(to) = edge["to"].as_u64() else {
            continue;
        };
        if str_of(&edge["outcome"]) == "read" && shown.insert(to) {
            walk(out, to, depth + 1, children, by_id, shown);
        }
    }
}

fn edge_line(edge: &Value, by_id: &HashMap<u64, &Value>) -> String {
    let site = &edge["site"];
    let written = str_of(&edge["written"]);
    let command = str_of(&edge["command"]);
    let cause = match str_of(&edge["cause"]) {
        "source" => format!("source {written}"),
        "load" => format!("load {written}"),
        "packageRequire" => {
            let package = &edge["package"];
            let mut text = String::from("package require ");
            if package["exact"].as_bool() == Some(true) {
                text.push_str("-exact ");
            }
            text.push_str(written);
            if let Some(requested) = package["requested"].as_str() {
                let _ = write!(text, " {requested}");
            }
            text
        }
        "namespaceImport" => format!("namespace import {written}"),
        "autoLoad" => format!("auto_load {command}"),
        "workspaceScan" => format!("{command} (defined by a workspace file)"),
        "openDocument" => format!("{command} (defined by an open document)"),
        other => format!("{other} {written}"),
    };

    let mut target = match edge["to"].as_u64().and_then(|id| by_id.get(&id)) {
        Some(node) => {
            let mut text = str_of(&node["path"]).to_owned();
            if str_of(&node["kind"]) == "library" {
                let _ = write!(
                    text,
                    " (library {} {})",
                    str_of(&node["library"]),
                    str_of(&node["version"])
                );
            }
            text
        }
        None => String::new(),
    };
    let package = &edge["package"];
    if package.is_object() && str_of(&package["resolution"]) != "none" {
        let mut via = format!(
            "{} {} via {}",
            str_of(&package["name"]),
            str_of(&package["version"]),
            str_of(&package["resolution"])
        );
        if let Some(declared) = package["declaredBy"].as_str() {
            let _ = write!(via, " {declared}");
        }
        if let Some(pack) = edge["pack"].as_object() {
            let _ = write!(
                via,
                " {} ({})",
                pack.get("name").map_or("", str_of),
                pack.get("tier").map_or("", str_of)
            );
        }
        target = if target.is_empty() {
            via
        } else {
            format!("{target} [{via}]")
        };
    }
    if let Some(index) = edge["tclIndex"].as_str() {
        let _ = write!(target, " [{index}]");
    }

    let outcome = match str_of(&edge["outcome"]) {
        "alreadyLoaded" => format!(" (already loaded: {})", str_of(&edge["repeat"])),
        "listed" => " (listed, not read)".to_owned(),
        "provided" => " (provided, no file)".to_owned(),
        "unresolved" => {
            let mut text = format!("unresolved: {}", str_of(&edge["reason"]));
            if let Some(path) = edge["target"].as_str() {
                if edge["targetBase"] == "tclIndex"
                    && let Some(index) = edge["tclIndex"].as_str()
                {
                    let _ = write!(text, " ({path}, relative to the directory of {index})");
                } else {
                    let _ = write!(text, " ({path})");
                }
            }
            if let Some(detail) = edge["detail"].as_str() {
                let _ = write!(text, "; {detail}");
            }
            target = String::new();
            text
        }
        _ => String::new(),
    };
    let arrow = if target.is_empty() && outcome.starts_with("unresolved") {
        format!("→ {outcome}")
    } else {
        format!("→ {target}{outcome}")
    };
    format!(
        "{}:{} {cause} {arrow}",
        site["line"].as_u64().unwrap_or(0),
        site["column"].as_u64().unwrap_or(0)
    )
}

fn files(out: &mut String, load_tree: &Value) {
    let mut listed = String::new();
    for node in array(&load_tree["nodes"]) {
        let path = str_of(&node["path"]);
        let sha = str_of(&node["sha256"]);
        if let Some(text) = node["text"].as_str() {
            let lang = match str_of(&node["kind"]) {
                "workspace" | "index" => "tcl",
                _ => "text",
            };
            let _ = writeln!(out, "\n### `{path}`\n");
            out.push_str(&fenced(lang, text));
        } else {
            let what = match str_of(&node["kind"]) {
                "library" => format!(
                    "library {} {}",
                    str_of(&node["library"]),
                    str_of(&node["version"])
                ),
                kind => kind.to_owned(),
            };
            let _ = writeln!(listed, "{path}  {what}  sha256:{sha}");
        }
    }
    if !listed.is_empty() {
        out.push_str("\n### Listed, not included\n\n");
        out.push_str(&fenced("text", &listed));
    }
}

/// `body` in a fence longer than any backtick run inside it.
fn fenced(lang: &str, body: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in body.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat((longest + 1).max(3));
    let newline = if body.ends_with('\n') || body.is_empty() {
        ""
    } else {
        "\n"
    };
    format!("{fence}{lang}\n{body}{newline}{fence}\n")
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn str_of(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

const fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bundle() -> Value {
        json!({
            "schema": 1,
            "generatedAt": "2026-12-04T12:00:00Z",
            "tclLsp": { "version": "2.1.8", "commit": "abc", "profile": "release" },
            "request": { "file": "main.tcl", "position": null, "minimize": null, "includeLibraries": false },
            "environment": {
                "dialect": { "dialect": "tcl8.6", "tier": "default", "evidence": "nothing",
                             "checked": [ { "tier": "directive", "chose": false }, { "tier": "default", "chose": true } ],
                             "languageId": "tcl" },
                "environment": null, "autoPath": [], "tclInstallations": [], "specPacks": []
            },
            "settings": { "effective": {}, "files": [] },
            "loadTree": {
                "nodes": [
                    { "id": 0, "kind": "workspace", "path": "main.tcl", "sha256": "aa", "text": "source a.tcl\nputs ```\n" },
                    { "id": 1, "kind": "workspace", "path": "a.tcl", "sha256": "bb", "text": "source main.tcl\n" }
                ],
                "edges": [
                    { "from": 0, "to": 1, "cause": "source", "written": "a.tcl", "outcome": "read",
                      "site": { "path": "main.tcl", "line": 1, "column": 8 } },
                    { "from": 1, "to": 0, "cause": "source", "written": "main.tcl", "outcome": "alreadyLoaded",
                      "repeat": "cycle", "site": { "path": "a.tcl", "line": 1, "column": 8 } },
                    { "from": 0, "to": null, "cause": "source", "written": "$x", "outcome": "unresolved",
                      "reason": "dynamicPath", "site": { "path": "main.tcl", "line": 3, "column": 8 } }
                ],
                "truncated": false
            },
            "minimized": null,
            "outputs": { "diagnostics": [ { "code": "W100" } ], "codeLenses": [] }
        })
    }

    #[test]
    fn the_tree_nests_a_file_under_the_edge_that_read_it() {
        assert_eq!(
            tree(&bundle()["loadTree"]),
            "main.tcl\n  1:8 source a.tcl → a.tcl\n    1:8 source main.tcl → main.tcl (already loaded: cycle)\n  3:8 source $x → unresolved: dynamicPath\n"
        );
    }

    #[test]
    fn the_bundle_reads_back_from_the_rendered_report() {
        let rendered = render(&bundle());
        assert!(rendered.contains("- **Dialect:** `tcl8.6`, chosen by **default**"));
        assert!(rendered.contains("````tcl\nsource a.tcl\nputs ```\n````"));
        assert_eq!(bundle_from_markdown(&rendered), Some(bundle()));
    }

    #[test]
    fn a_bare_json_bundle_reads_back_too() {
        let text = serde_json::to_string(&bundle()).unwrap();
        assert_eq!(bundle_from_markdown(&text), Some(bundle()));
        assert_eq!(bundle_from_markdown("# nothing here\n"), None);
    }
}
