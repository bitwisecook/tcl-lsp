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

//! Full-text search and section listing for the bundled KCS feature pages.

use std::path::PathBuf;

use rusqlite::{Connection, OpenFlags};
use tcl_dialect::DialectProfile;

/// The KCS help database, built at compile time by `build.rs` (from
/// `docs/kcs/features/*.md`) into `$OUT_DIR` and embedded here.
static KCS_DB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/kcs_help.db"));

/// A KCS feature row. `rank`/`category` are only populated for search results;
/// `list_features` groups by category separately.
pub struct Feature {
    /// Display name.
    pub name: String,
    /// Short description.
    pub summary: String,
    /// Catalogue section.
    pub category: String,
    /// Usage instructions.
    pub how_to_use: String,
    /// Repository path to the source page.
    pub file: String,
    /// Relevance score for a search result.
    pub rank: Option<f64>,
    /// Normalised tags from the source page.
    pub applies_to: Vec<String>,
}

impl Feature {
    /// The lowercased searchable blob used by the dialect filter (`surface` is
    /// always empty for these rows).
    fn dialect_haystack(&self) -> String {
        format!(
            "{} {} {} {} {} {}",
            self.name, self.summary, "", self.category, self.how_to_use, self.file
        )
        .to_lowercase()
    }

    /// Whether this row matches the selected profile's help terms.
    #[must_use]
    pub fn matches_profile(&self, dialect: Option<&DialectProfile>) -> bool {
        dialect.is_none_or(|profile| {
            if profile.help_terms.is_empty() {
                return true;
            }
            let haystack = self.dialect_haystack();
            profile
                .help_terms
                .iter()
                .any(|term| haystack.contains(term))
        })
    }

    /// JSON view for embedders (the MCP `help` tool). `rank` is included only
    /// for search results.
    fn to_json(&self) -> serde_json::Value {
        let mut v = serde_json::json!({
            "name": self.name,
            "summary": self.summary,
            "category": self.category,
            "how_to_use": self.how_to_use,
            "file": self.file,
            "applies_to": self.applies_to,
        });
        if let Some(rank) = self.rank {
            v.as_object_mut()
                .expect("json object")
                .insert("rank".to_owned(), serde_json::json!(rank));
        }
        v
    }
}

/// Structured KCS help lookup for embedders (the native MCP `help` tool).
///
/// Searches for `query` (empty → the full feature catalogue), filtered by
/// `dialect`, capped at `limit` matches. Returns a JSON value:
/// `{query, matches, count}` on a hit, `{error, available_sections}` when a
/// non-empty query matches nothing, or `{sections}` for the empty-query
/// catalogue.
#[must_use]
pub fn help_json(query: &str, profile: Option<&DialectProfile>, limit: usize) -> serde_json::Value {
    let (conn, path) = match load_db() {
        Ok(pair) => pair,
        Err(e) => return serde_json::json!({ "error": format!("KCS help DB: {e}") }),
    };
    let result = help_json_impl(&conn, query, profile, limit);
    drop(conn);
    let _ = std::fs::remove_file(&path);
    result
}

fn help_json_impl(
    conn: &Connection,
    query: &str,
    profile: Option<&DialectProfile>,
    limit: usize,
) -> serde_json::Value {
    if query.trim().is_empty() {
        let grouped = match list_features(conn) {
            Ok(g) => g,
            Err(e) => return serde_json::json!({ "error": e.to_string() }),
        };
        let sections: Vec<serde_json::Value> = grouped
            .into_iter()
            .filter_map(|(category, feats)| {
                let feats: Vec<serde_json::Value> = feats
                    .iter()
                    .filter(|f| f.matches_profile(profile))
                    .map(Feature::to_json)
                    .collect();
                (!feats.is_empty())
                    .then(|| serde_json::json!({ "category": category, "features": feats }))
            })
            .collect();
        return serde_json::json!({ "sections": sections });
    }

    let feats = match search_help(conn, query, limit) {
        Ok(f) => f,
        Err(e) => return serde_json::json!({ "error": e.to_string() }),
    };
    let matches: Vec<serde_json::Value> = feats
        .iter()
        .filter(|f| f.matches_profile(profile))
        .map(Feature::to_json)
        .collect();
    if matches.is_empty() {
        let available: Vec<String> = list_features(conn)
            .map_or_default(|g| g.into_iter().map(|(category, _)| category).collect());
        return serde_json::json!({
            "error": format!("No features match '{query}'"),
            "available_sections": available,
        });
    }
    serde_json::json!({ "query": query, "matches": matches, "count": matches.len() })
}

/// Write the embedded DB to a unique temp file and open it read-only. Returns
/// the connection and the temp path (removed by the caller once queries are
/// done).
fn load_db() -> anyhow::Result<(Connection, PathBuf)> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut path = std::env::temp_dir();
    path.push(format!("tcl_kcs_help_{}_{nanos}.db", std::process::id()));
    std::fs::write(&path, KCS_DB)?;
    let conn = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    Ok((conn, path))
}

/// Sorted `applies_to` tags for a feature file.
fn fetch_tags(conn: &Connection, file: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT tag FROM feature_tags WHERE file = ?1 ORDER BY tag")?;
    let tags = stmt
        .query_map([file], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(tags)
}

/// Full-text search across KCS features, ranked by relevance. Falls back to a
/// `LIKE` scan if the FTS `MATCH` query
/// errors.
fn search_help(conn: &Connection, query: &str, limit: usize) -> anyhow::Result<Vec<Feature>> {
    let safe = query.replace('"', "\"\"");
    let match_expr = format!("\"{safe}\" OR {safe}*");
    let limit_i = i64::try_from(limit).unwrap_or(i64::MAX);

    let fts = (|| -> rusqlite::Result<Vec<Feature>> {
        let mut stmt = conn.prepare(
            "SELECT name, summary, category, how_to_use, file, rank \
             FROM kcs_features WHERE kcs_features MATCH ?1 ORDER BY rank LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(rusqlite::params![match_expr, limit_i], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, f64>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .map(
                |(name, summary, category, how_to_use, file, rank)| Feature {
                    name,
                    summary,
                    category,
                    how_to_use,
                    file,
                    rank: Some(rank),
                    applies_to: Vec::new(),
                },
            )
            .collect())
    })();

    let mut features = if let Ok(rows) = fts {
        rows
    } else {
        // Fallback: simple LIKE search (`except OperationalError`).
        {
            let like = format!("%{query}%");
            let mut stmt = conn.prepare(
                "SELECT name, summary, category, how_to_use, file, 0 as rank \
                 FROM kcs_features WHERE name LIKE ?1 OR summary LIKE ?1 OR how_to_use LIKE ?1 \
                 ORDER BY name LIMIT ?2",
            )?;
            let rows = stmt
                .query_map(rusqlite::params![like, limit_i], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, f64>(5)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows.into_iter()
                .map(
                    |(name, summary, category, how_to_use, file, rank)| Feature {
                        name,
                        summary,
                        category,
                        how_to_use,
                        file,
                        rank: Some(rank),
                        applies_to: Vec::new(),
                    },
                )
                .collect()
        }
    };

    for f in &mut features {
        f.applies_to = fetch_tags(conn, &f.file)?;
    }
    Ok(features)
}

/// All features grouped by category, in `(category, name)` order.
/// Categories appear in first-seen order, which — because the
/// query is `ORDER BY category, name` — is sorted category order.
fn list_features(conn: &Connection) -> anyhow::Result<Vec<(String, Vec<Feature>)>> {
    let mut stmt = conn.prepare(
        "SELECT name, summary, category, how_to_use, file \
         FROM kcs_features ORDER BY category, name",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut catalogue: Vec<(String, Vec<Feature>)> = Vec::new();
    for (name, summary, category, how_to_use, file) in rows {
        let applies_to = fetch_tags(conn, &file)?;
        let feature = Feature {
            name,
            summary,
            category: category.clone(),
            how_to_use,
            file,
            rank: None,
            applies_to,
        };
        if let Some((_, features)) = catalogue.iter_mut().find(|(c, _)| *c == category) {
            features.push(feature);
        } else {
            catalogue.push((category, vec![feature]));
        }
    }
    Ok(catalogue)
}

/// Search the bundled database, ordered by relevance.
///
/// # Errors
/// Returns an error when the embedded index cannot be opened or read.
pub fn search(query: &str, limit: usize) -> anyhow::Result<Vec<Feature>> {
    query_database(|connection| search_help(connection, query, limit))
}

/// Read the bundled catalogue in section and feature order.
///
/// # Errors
/// Returns an error when the embedded index cannot be opened or read.
pub fn sections() -> anyhow::Result<Vec<(String, Vec<Feature>)>> {
    query_database(list_features)
}

fn query_database<T>(query: impl FnOnce(&Connection) -> anyhow::Result<T>) -> anyhow::Result<T> {
    let (connection, path) = load_db()?;
    let result = query(&connection);
    drop(connection);
    let _ = std::fs::remove_file(path);
    result
}
