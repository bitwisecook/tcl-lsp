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

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tcl_lsp_core::workspace_index::persistence::{self, inspection};
use tcl_lsp_server::{canonical_file_uri, uri_norm::file_path};

use super::browse::database_id;
use inspection::Table;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Link {
    pub label: String,
    /// JSON Pointer in the originating record (empty for the record as a whole).
    pub from: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub table: Table,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub property: String,
}

impl Link {
    pub(super) fn new(
        from: impl Into<String>,
        label: impl Into<String>,
        table: Table,
        key: impl Into<String>,
        property: impl Into<String>,
    ) -> Self {
        Self {
            label: label.into(),
            from: from.into(),
            id: None,
            table,
            key: Some(key.into()),
            property: property.into(),
        }
    }

    pub(super) fn provenance(label: &str, from: &str) -> Self {
        Self {
            label: label.into(),
            from: from.into(),
            id: None,
            table: Table::Artifacts,
            key: None,
            property: "/producer/source".into(),
        }
    }
}

pub(super) fn child_pointer(parent: &str, key: &str) -> String {
    format!("{parent}/{}", key.replace('~', "~0").replace('/', "~1"))
}

pub(super) fn definition_links(database: &Path, record: &Value) -> Vec<Link> {
    let mut references = BTreeMap::<&str, Vec<String>>::new();
    command_references(&record["facts"], "/facts", &mut references);
    if let Some(rows) = record["contents"].as_array() {
        for (index, row) in rows.iter().enumerate() {
            command_references(
                &row["facts"],
                &format!("/contents/{index}/facts"),
                &mut references,
            );
        }
    } else {
        command_references(
            &record["contents"]["facts"],
            "/contents/facts",
            &mut references,
        );
    }
    if references.is_empty() {
        return Vec::new();
    }
    let Ok(sites) =
        inspection::command_definition_sites(database, &references.keys().copied().collect())
    else {
        return Vec::new();
    };
    sites
        .into_iter()
        .flat_map(|site| {
            let label = format!("{} · {}", site.name, site.key.replace('\0', " → "));
            references[site.name.as_str()]
                .iter()
                .map(move |from| Link::new(from, &label, Table::Files, &site.key, &site.property))
        })
        .collect()
}

fn command_references<'a>(
    facts: &'a Value,
    path: &str,
    references: &mut BTreeMap<&'a str, Vec<String>>,
) {
    for (field, name_field) in [
        ("invocations", "resolved_user_definition"),
        ("command_links", "target_qname"),
    ] {
        let rows = facts["records"][field].as_array().into_iter().flatten();
        for (index, row) in rows.enumerate() {
            if let Some(name) = row[name_field].as_str() {
                references
                    .entry(name)
                    .or_default()
                    .push(format!("{path}/records/{field}/{index}/{name_field}"));
            }
        }
    }
}

fn native_reference(text: &str) -> Option<PathBuf> {
    if text.starts_with("file://") {
        return file_path(text);
    }
    let path = Path::new(text);
    (path.is_absolute() && !text.contains(['\n', '\r', '\0'])).then(|| path.to_owned())
}

fn source_references(
    value: &Value,
    pointer: &str,
    references: &mut BTreeMap<PathBuf, BTreeSet<String>>,
) {
    match value {
        Value::Array(values) => {
            for (index, value) in values.iter().enumerate() {
                source_references(value, &format!("{pointer}/{index}"), references);
            }
        }
        Value::Object(fields) => {
            for (field, value) in fields {
                let property = child_pointer(pointer, field);
                if let Some(path) = native_reference(field) {
                    references.entry(path).or_default().insert(property.clone());
                }
                source_references(value, &property, references);
            }
        }
        Value::String(text) => {
            if let Some(path) = native_reference(text) {
                references
                    .entry(path)
                    .or_default()
                    .insert(pointer.to_owned());
            }
        }
        _ => {}
    }
}

pub(super) struct SourceLinks {
    references: BTreeMap<PathBuf, BTreeSet<String>>,
}

impl SourceLinks {
    pub(super) fn new() -> Self {
        Self {
            references: BTreeMap::new(),
        }
    }

    pub(super) fn extend(&mut self, data: &Value, pointer: &str) {
        source_references(data, pointer, &mut self.references);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.references.is_empty()
    }

    pub(super) fn resolve(
        &self,
        database: &Path,
        candidates: impl IntoIterator<Item = PathBuf>,
        current_file: Option<&str>,
    ) -> Vec<Link> {
        candidates
            .into_iter()
            .filter_map(|path| self.links_in(database, &path, current_file))
            .flatten()
            .collect()
    }

    fn links_in(
        &self,
        database: &Path,
        candidate: &Path,
        current_file: Option<&str>,
    ) -> Option<Vec<Link>> {
        let producer = persistence::inspect_producer(candidate).ok()?;
        let source = &producer["producer"]["source"];
        let keys: BTreeMap<_, _> = self
            .references
            .iter()
            .filter_map(|(path, fields)| Some((source_key(source, path)?, fields)))
            .collect();
        if keys.is_empty() {
            return None;
        }
        let present = inspection::present_files(candidate, &keys.keys().cloned().collect()).ok()?;
        let same_database = database == candidate;
        let id = (!same_database).then(|| database_id(candidate));
        let label = if let Some(directory) = library_directory(source) {
            format!("Library file · {directory}")
        } else if same_database {
            "Indexed file".to_owned()
        } else {
            let root = source["roots"][0].as_str().unwrap_or_default();
            format!("Workspace file · {root}")
        };
        Some(
            keys.into_iter()
                .filter(|(key, _)| {
                    !(same_database && current_file == Some(key)) && present.contains(key)
                })
                .flat_map(|(key, fields)| {
                    fields.iter().map({
                        let label = label.clone();
                        let id = id.clone();
                        move |field| {
                            let mut link = Link::new(field, &label, Table::Files, &key, "/key");
                            link.id.clone_from(&id);
                            link
                        }
                    })
                })
                .collect(),
        )
    }
}

fn source_key(source: &Value, path: &Path) -> Option<String> {
    if let Some(dir) = library_directory(source) {
        let relative = path.strip_prefix(dir).ok()?;
        (!relative.as_os_str().is_empty()).then_some(relative.to_str()?.to_owned())
    } else if source["kind"] == "artifact" {
        None
    } else {
        Some(canonical_file_uri(path)?.as_str().to_owned())
    }
}

pub(super) fn library_directory(source: &Value) -> Option<&str> {
    // registry-axis-ok: irreducible — producer metadata identifies the cache layer; until never
    (source["kind"] == "library").then_some(source["directory"].as_str())?
}
