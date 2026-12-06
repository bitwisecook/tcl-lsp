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

//! Render the bundled KCS help catalogue and search results for the CLI.

use std::io::Write as _;

use serde_json::{Map, Value, json};
use tcl_cli_support::{OutputTarget, ensure_ascii, write_text_output};
use tcl_dialect::DialectProfile;
use tcl_kcs_help::{Feature, search, sections};

/// JSON object for a catalogue feature (row dict:
/// `name`, `summary`, `how_to_use`, `file`, `applies_to` — category is the
/// grouping key, not a field).
fn catalogue_feature_json(feature: &Feature) -> Value {
    json!({
        "name": feature.name,
        "summary": feature.summary,
        "how_to_use": feature.how_to_use,
        "file": feature.file,
        "applies_to": feature.applies_to,
    })
}

/// JSON object for a search result (row dict, key
/// order: `name`, `summary`, `category`, `how_to_use`, `file`, `rank`,
/// `applies_to`).
fn search_result_json(feature: &Feature) -> Value {
    let mut obj = Map::new();
    obj.insert("name".to_owned(), json!(feature.name));
    obj.insert("summary".to_owned(), json!(feature.summary));
    obj.insert("category".to_owned(), json!(feature.category));
    obj.insert("how_to_use".to_owned(), json!(feature.how_to_use));
    obj.insert("file".to_owned(), json!(feature.file));
    obj.insert("rank".to_owned(), json!(feature.rank));
    obj.insert("applies_to".to_owned(), json!(feature.applies_to));
    Value::Object(obj)
}

/// Prefix a text rendering with one header line naming an active `--dialect`
/// filter, so a filtered listing is not read as the whole catalogue. `None`
/// (`--dialect all`) filters nothing and gets no header.
fn with_dialect_header(dialect: Option<&DialectProfile>, body: String) -> String {
    match dialect {
        Some(profile) => format!(
            "dialect filter: {} [{}]\n{body}",
            profile.display_name, profile.name
        ),
        None => body,
    }
}

/// Render the catalogue as text.
fn render_catalogue(catalogue: &[(String, Vec<Feature>)]) -> String {
    if catalogue.is_empty() {
        return "no help entries found".to_owned();
    }
    // Categories sorted case-insensitively; features sorted by name.
    let mut cats: Vec<&(String, Vec<Feature>)> = catalogue.iter().collect();
    cats.sort_by_key(|(c, _)| c.to_lowercase());
    let mut lines: Vec<String> = Vec::new();
    for (category, features) in cats {
        let mut sorted: Vec<&Feature> = features.iter().collect();
        sorted.sort_by_key(|f| f.name.to_lowercase());
        lines.push(format!("{category} ({}):", sorted.len()));
        for feature in sorted {
            let name = {
                let trimmed = feature.name.trim();
                if trimmed.is_empty() {
                    "<unnamed>"
                } else {
                    trimmed
                }
            };
            let summary = feature.summary.trim();
            if summary.is_empty() {
                lines.push(format!("  {name}"));
            } else {
                lines.push(format!("  {name}: {summary}"));
            }
        }
    }
    lines.join("\n")
}

/// Render search results as text.
fn render_search_results(results: &[Feature], query: &str) -> String {
    let match_word = if results.len() == 1 {
        "match"
    } else {
        "matches"
    };
    let mut lines: Vec<String> = vec![format!("{} {match_word} for '{query}':", results.len())];
    for result in results {
        let name = {
            let trimmed = result.name.trim();
            if trimmed.is_empty() {
                "<unnamed>".to_owned()
            } else {
                trimmed.to_owned()
            }
        };
        let category = result.category.trim();
        let summary = result.summary.trim();
        let file = result.file.trim();
        let heading = if category.is_empty() {
            name
        } else {
            format!("{name} [{category}]")
        };
        lines.push(format!("- {heading}"));
        if !summary.is_empty() {
            lines.push(format!("  {summary}"));
        }
        if !file.is_empty() {
            lines.push(format!("  file: {file}"));
        }
    }
    lines.join("\n")
}

/// `tcl help` (`docs`) — search the bundled KCS help database.
pub fn run_help(
    query: &[String],
    dialect: Option<&DialectProfile>,
    limit: usize,
    json: bool,
    output: Option<&std::path::Path>,
) -> anyhow::Result<u8> {
    if limit < 1 {
        anyhow::bail!("--limit must be >= 1");
    }

    let target = OutputTarget::from_arg(output);
    let query_str = query.join(" ");
    let query_str = query_str.trim();

    if query_str.is_empty() {
        let mut catalogue = sections()?;
        if dialect.is_some() {
            for (_, features) in &mut catalogue {
                features.retain(|f| f.matches_profile(dialect));
            }
            catalogue.retain(|(_, features)| !features.is_empty());
        }
        if json {
            write_text_output(&target, &catalogue_json(&catalogue))?;
        } else {
            write_text_output(
                &target,
                &with_dialect_header(dialect, render_catalogue(&catalogue)),
            )?;
        }
        return Ok(u8::from(catalogue.is_empty()));
    }

    let search_limit = if dialect.is_none() {
        limit
    } else {
        (limit * 5).max(limit)
    };
    let mut results = search(query_str, search_limit)?;
    results.retain(|f| f.matches_profile(dialect));
    results.truncate(limit);

    if json {
        let arr: Vec<Value> = results.iter().map(search_result_json).collect();
        let text = ensure_ascii(&serde_json::to_string_pretty(&Value::Array(arr))?);
        write_text_output(&target, &text)?;
    } else if results.is_empty() {
        tcl_cli_support::errln!("no KCS help matches for '{query_str}'");
    } else {
        write_text_output(
            &target,
            &with_dialect_header(dialect, render_search_results(&results, query_str)),
        )?;
    }

    if !results.is_empty() {
        return Ok(0);
    }

    if !json {
        let catalogue = sections()?;
        if !catalogue.is_empty() {
            let mut cats: Vec<&(String, Vec<Feature>)> = catalogue.iter().collect();
            cats.sort_by_key(|(c, _)| c.to_lowercase());
            let mut err = tcl_cli_support::sink::stderr();
            let _ = writeln!(err, "available sections:");
            for (category, _) in cats {
                let _ = writeln!(err, "  {category}");
            }
        }
    }
    Ok(1)
}

/// JSON for the catalogue: `{category: [feature, ...]}`
/// (2-space-indented JSON), category order preserved.
fn catalogue_json(catalogue: &[(String, Vec<Feature>)]) -> String {
    let mut obj = Map::new();
    for (category, features) in catalogue {
        let arr: Vec<Value> = features.iter().map(catalogue_feature_json).collect();
        obj.insert(category.clone(), Value::Array(arr));
    }
    ensure_ascii(
        &serde_json::to_string_pretty(&Value::Object(obj)).unwrap_or_else(|_| "{}".to_owned()),
    )
}
