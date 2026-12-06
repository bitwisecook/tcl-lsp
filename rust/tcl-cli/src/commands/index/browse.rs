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
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Value, json};

use tcl_compiler::codegen::cache as bytecode;
use tcl_lsp_core::vfs::{DirEntry, Metadata, NativeStore, SourceStore};
use tcl_lsp_core::workspace_index::persistence::{self, inspection};
use tcl_spectcl::cache::inspect_evaluated;

use inspection::Table;

impl From<crate::cli::IndexTable> for Table {
    fn from(table: crate::cli::IndexTable) -> Self {
        match table {
            crate::cli::IndexTable::Files => Self::Files,
            crate::cli::IndexTable::Contexts => Self::Contexts,
            crate::cli::IndexTable::Artifacts => Self::Artifacts,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub(super) enum Request {
    Databases,
    Database {
        id: String,
    },
    List {
        id: String,
        table: Table,
        after: Option<String>,
        #[serde(default)]
        query: String,
    },
    Record {
        id: String,
        table: Table,
        key: String,
    },
    Validate {
        id: String,
        table: Table,
        key: String,
    },
    Drop {
        id: String,
        table: Table,
        key: String,
        epoch: u64,
        revision: String,
    },
}

pub(super) struct Catalog {
    scoped: Option<PathBuf>,
}

impl Catalog {
    pub(super) fn new(scoped: Option<&Path>) -> Self {
        Self {
            scoped: scoped.map(Path::to_path_buf),
        }
    }

    fn paths(&self) -> std::io::Result<Vec<PathBuf>> {
        self.scoped
            .as_ref()
            .map_or_else(persistence::databases, |path| Ok(vec![path.clone()]))
    }

    pub(super) fn execute(&self, request: Request) -> anyhow::Result<Value> {
        match request {
            Request::Databases => Ok(json!(self.paths()?.iter().map(|path| {
                let id = database_id(path);
                match inspection::database(path) {
                    Ok(mut data) => {
                        data["id"] = json!(id);
                        data["label"] = json!(database_label(path, &data));
                        data
                    }
                    Err(error) => json!({"id": id, "label": database_label(path, &Value::Null), "error": error.to_string()}),
                }
            }).collect::<Vec<_>>())),
            Request::Database { id } => {
                let path = self.resolve(&id)?;
                let mut data = inspection::database(&path).map_err(anyhow::Error::from_boxed)?;
                data["label"] = json!(database_label(&path, &data));
                Ok(data)
            }
            Request::List { id, table, after, query } => Ok(serde_json::to_value(
                inspection::page(&self.resolve(&id)?, table, after.as_deref(), &query)
                    .map_err(anyhow::Error::from_boxed)?,
            )?),
            Request::Record { id, table, key } => record(&self.resolve(&id)?, table, &key),
            Request::Validate { id, table, key } => validate(&self.resolve(&id)?, table, &key),
            Request::Drop { id, table, key, epoch, revision } => {
                let path = self.resolve(&id)?;
                anyhow::ensure!(persistence::databases()?.contains(&path), "only entries in the active cache directory can be dropped");
                inspection::drop_entry(&path, table, &key, epoch, &revision)
                    .map_err(anyhow::Error::from_boxed)?;
                Ok(json!({"dropped": true}))
            }
        }
    }

    pub(super) fn single_database(&self) -> anyhow::Result<String> {
        let paths = self.paths()?;
        let [path] = paths.as_slice() else {
            anyhow::bail!("select one saved database with --database PATH");
        };
        Ok(database_id(path))
    }

    fn resolve(&self, id: &str) -> anyhow::Result<PathBuf> {
        self.paths()?
            .into_iter()
            .find(|path| database_id(path) == id)
            .ok_or_else(|| anyhow::anyhow!("index database no longer exists"))
    }
}

fn database_id(path: &Path) -> String {
    format!(
        "{:032x}",
        persistence::digest(path.as_os_str().as_encoded_bytes())
    )
}

fn database_label(path: &Path, data: &Value) -> String {
    let source = &data["producer"]["source"];
    let file_name = |path: &Path| {
        path.file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned()
    };
    if let Some(candidate) = source["file"]
        .as_str()
        .or_else(|| source["directory"].as_str())
    {
        return file_name(Path::new(candidate));
    }
    if let Some(root) = source["roots"][0]
        .as_str()
        .and_then(tcl_lsp_server::uri_norm::file_path)
    {
        return file_name(&root);
    }
    file_name(path)
}

fn record(path: &Path, table: Table, key: &str) -> anyhow::Result<Value> {
    match table {
        Table::Files => file_record(path, key),
        Table::Contexts => inspection::context(path, key).map_err(anyhow::Error::from_boxed),
        Table::Artifacts => artifact_record(path, key),
    }
}

fn file_record(path: &Path, key: &str) -> anyhow::Result<Value> {
    let mut record = inspection::file(path, key).map_err(anyhow::Error::from_boxed)?;
    let uri = file_key_uri(key);
    if tcl_lsp_server::uri_norm::file_path(uri).is_some() {
        let keys = tcl_lsp_server::document_artifact_keys(uri);
        let present =
            inspection::present_artifacts(path, &keys).map_err(anyhow::Error::from_boxed)?;
        record["links"] = json!(
            keys.into_iter()
                .zip(present)
                .zip(["Saved diagnostics", "Open-tab facts"])
                .filter(|((_, present), _)| *present)
                .map(|((key, _), label)| json!({"table": "artifacts", "key": format!("{key:032x}"), "label": label}))
                .collect::<Vec<_>>()
        );
    }
    Ok(record)
}

fn file_key_uri(key: &str) -> &str {
    key.strip_prefix("view:")
        .and_then(|view| view.split_once('\0'))
        .map_or(key, |(uri, _)| uri)
}

fn artifact_record(path: &Path, key: &str) -> anyhow::Result<Value> {
    let artifact = inspection::artifact(path, key).map_err(anyhow::Error::from_boxed)?;
    let mut details = artifact.details;
    if artifact.authenticated {
        if details["kind"] == "Evaluated SpecTcl" {
            let snapshot = inspect_evaluated(&artifact.payload)
                .ok_or_else(|| anyhow::anyhow!("invalid SpecTcl registration snapshot"))?;
            details["registrations"] = serde_json::to_value(snapshot)?;
        } else if let Some(module) = bytecode::decode(&artifact.payload) {
            details["dialect"] = json!(module.profile.name);
            details["namespace"] = json!(module.source_namespace);
            if let Some(manifest) = &module.manifest {
                details["manifest"] = json!({
                    "abiVersion": manifest.abi_version,
                    "environment": manifest.environment,
                    "release": manifest.release,
                    "build": format!("{:?}", manifest.build),
                    "packages": manifest.packages,
                    "packs": manifest.packs,
                    "intrinsicTableHash": manifest.intrinsic_table_hash,
                    "embeddedStdlibRevision": manifest.embedded_stdlib_revision,
                });
            }
            details["disassembly"] = tcl_explorer::asm::serialise_cached_asm(&module);
            details["source"] = json!(module.source);
        } else {
            details["kind"] = json!("Unknown authenticated artifact");
        }
    } else if let Ok(raw) = serde_json::from_slice::<&RawValue>(&artifact.payload) {
        let mut data = display_json(raw)?;
        let rows: Vec<_> = if let Some(rows) = data.as_array_mut() {
            rows.iter_mut().collect()
        } else {
            vec![&mut data]
        };
        let mut files = BTreeSet::new();
        for row in rows {
            if let Some(uri) = row["uri"].as_str().filter(|uri| !uri.is_empty()) {
                files.insert(uri.to_owned());
            }
            if row["seed"].is_array() {
                let bytes: Vec<u8> = serde_json::from_value(row["seed"].take())?;
                row["facts"] =
                    inspection::diagnostic_seed(&bytes).map_err(anyhow::Error::from_boxed)?;
            }
        }
        if !files.is_empty() {
            details["links"] = json!(
                files
                    .into_iter()
                    .map(|uri| { json!({"table": "files", "key": uri, "label": uri}) })
                    .collect::<Vec<_>>()
            );
        }
        details["contents"] = data;
    } else {
        details["kind"] = json!("Compiler item trees");
        details["contents"] =
            inspection::item_trees(&artifact.payload).map_err(anyhow::Error::from_boxed)?;
    }
    Ok(details)
}

// Render only this explorer's large integers as strings before the JSON
// decoder or browser can round them. Leave the saved payload intact.
fn display_json(raw: &RawValue) -> serde_json::Result<Value> {
    const JS_SAFE: u64 = (1 << 53) - 1;
    let text = raw.get();
    if text.starts_with('{') {
        let fields: BTreeMap<String, &RawValue> = serde_json::from_str(text)?;
        return fields
            .into_iter()
            .map(|(key, value)| Ok((key, display_json(value)?)))
            .collect::<Result<_, _>>()
            .map(Value::Object);
    }
    if text.starts_with('[') {
        let entries: Vec<&RawValue> = serde_json::from_str(text)?;
        return entries
            .into_iter()
            .map(display_json)
            .collect::<Result<_, _>>()
            .map(Value::Array);
    }
    if text
        .trim_start_matches('-')
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        && !text
            .parse::<i64>()
            .is_ok_and(|value| value.unsigned_abs() <= JS_SAFE)
    {
        return Ok(Value::String(text.to_owned()));
    }
    serde_json::from_str(text)
}

fn source_for_file(producer: &Value, key: &str) -> Option<PathBuf> {
    let source = &producer["producer"]["source"];
    let key = file_key_uri(key);
    if let Some(path) = tcl_lsp_server::uri_norm::file_path(key) {
        return Some(path);
    }
    let path = Path::new(key);
    if path
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return Some(Path::new(source["directory"].as_str()?).join(path));
    }
    None
}

fn validate(path: &Path, table: Table, key: &str) -> anyhow::Result<Value> {
    let producer = persistence::inspect_producer(path).map_err(anyhow::Error::from_boxed)?;
    match table {
        Table::Files => {
            let source = source_for_file(&producer, key)
                .ok_or_else(|| anyhow::anyhow!("no saved disk path for this file"))?;
            inspection::validate_file(path, key, &source).map_err(anyhow::Error::from_boxed)
        }
        Table::Contexts => {
            inspection::context(path, key).map_err(anyhow::Error::from_boxed)?;
            Ok(
                json!({"integrity": "readable", "sourceCheck": "Validate the files linked to this context"}),
            )
        }
        Table::Artifacts => validate_artifact(path, key, &producer["producer"]["source"]),
    }
}

fn validate_artifact(path: &Path, key: &str, source: &Value) -> anyhow::Result<Value> {
    let artifact = inspection::artifact(path, key).map_err(anyhow::Error::from_boxed)?;
    let file = source["file"].as_str();
    if let Some(hash) = artifact.source_digest {
        if source["namespace"] == "vm.warmup"
            && let Some(module) = bytecode::decode(&artifact.payload)
        {
            let root = tcl_vm::Vm::autoload_source(module.profile.vm_runtime_version);
            return Ok(json!({
                "integrity": "authenticated",
                "matched": persistence::digest(root.as_bytes()) == hash,
                "source": file,
                "dialect": module.profile.name,
                "sourceCheck": "Embedded autoloader source in this build",
            }));
        }
        if let Some(files) = source["files"].as_array() {
            let inputs: Option<Vec<_>> = files
                .iter()
                .map(|file| {
                    let path = Path::new(file.as_str()?);
                    let current = if let Some(text) = tcl_spectcl::bundled::embedded_source(path) {
                        persistence::digest(text.as_bytes())
                    } else {
                        persistence::digest(&inspection::bounded_read(path).ok()?)
                    };
                    Some((path, current))
                })
                .collect();
            let matched = inputs
                .is_some_and(|inputs| tcl_spectcl::cache::merged_source_digest(inputs) == hash);
            return Ok(json!({
                "integrity": "authenticated", "matched": matched, "sources": files,
                "sourceCheck": "Original sources in SpecTcl merge order",
            }));
        }
        if let Some(file) = file {
            let path = Path::new(file);
            let matched = tcl_spectcl::bundled::embedded_source(path).map_or_else(
                || inspection::source_matches(path, hash),
                |text| persistence::digest(text.as_bytes()) == hash,
            );
            return Ok(json!({
                "integrity": "authenticated",
                "matched": matched,
                "source": file,
                "sourceCheck": if source["namespace"] == "vm.library" { "Tcl library file" } else { "Root SpecTcl source" },
            }));
        }
    }
    if !artifact.authenticated
        && let Ok(contents) = serde_json::from_slice::<&RawValue>(&artifact.payload)
        && let Some(result) = validate_json_artifact(contents)?
    {
        return Ok(result);
    }
    Ok(json!({
        "integrity": if artifact.authenticated { "authenticated" } else { "checksum matched" },
        "sourceCheck": "This record has no directly comparable disk source digest",
        "source": file,
    }))
}

#[derive(Deserialize)]
struct SavedSource<'a> {
    uri: Option<String>,
    #[serde(borrow)]
    text: Option<&'a RawValue>,
    #[serde(borrow)]
    dependencies: Option<&'a RawValue>,
    #[serde(borrow)]
    inputs: Option<&'a RawValue>,
    workspace: Option<bool>,
}

fn validate_json_artifact(contents: &RawValue) -> anyhow::Result<Option<Value>> {
    let raw = contents.get();
    let rows: Vec<SavedSource<'_>> = if raw.starts_with('[') {
        serde_json::from_str(raw)?
    } else if raw.starts_with('{') {
        let row: SavedSource<'_> = serde_json::from_str(raw)?;
        if let Some(probes) = row.inputs {
            let matched =
                tcl_lsp_server::validate_index_probes(probes.get().as_bytes(), &ValidationSource)?;
            return Ok(Some(
                json!({"integrity": "checksum matched", "matched": matched, "sourceCheck": "Saved discovery paths and directory listings"}),
            ));
        }
        vec![row]
    } else {
        return Ok(None);
    };
    let mut checks = Vec::new();
    for row in rows {
        let (Some(path), Some(hash)) = (
            row.uri
                .as_deref()
                .and_then(tcl_lsp_server::uri_norm::file_path),
            row.text
                .and_then(|hash| serde_json::from_str::<u128>(hash.get()).ok()),
        ) else {
            continue;
        };
        let source_matched = inspection::source_matches(&path, hash);
        let probes_matched = row
            .dependencies
            .map(|probes| {
                tcl_lsp_server::validate_index_probes(probes.get().as_bytes(), &ValidationSource)
            })
            .transpose()?;
        checks.push(
            json!({"source": path, "sourceMatched": source_matched, "probesMatched": probes_matched,
            "workspaceProof": row.workspace}),
        );
    }
    if checks.is_empty() {
        return Ok(None);
    }
    let matched = checks
        .iter()
        .all(|result| result["sourceMatched"] == true && result["probesMatched"] != false);
    Ok(Some(json!({
        "integrity": "checksum matched", "matched": matched, "checks": checks,
        "sourceCheck": "Saved source bytes and recorded path probes",
    })))
}

#[derive(Debug)]
struct ValidationSource;

impl SourceStore for ValidationSource {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        inspection::bounded_read(path)
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        String::from_utf8(self.read(path)?)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        NativeStore.read_dir(path)
    }

    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        NativeStore.metadata(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        NativeStore.canonicalize(path)
    }

    fn write(&self, _path: &Path, _contents: &[u8]) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }

    fn create_dir_all(&self, _path: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_source_and_dependency_hashes_keep_all_128_bits() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let uri = tcl_lsp_server::canonical_file_uri(&path).unwrap();
        let hash = persistence::digest(&std::fs::read(&path).unwrap());
        assert!(hash > u128::from(u64::MAX));
        let encoded = format!(
            r#"{{"uri":{},"text":{hash},"dependencies":[[{},"Bytes",{hash}]],"count":2}}"#,
            json!(uri.as_str()),
            json!(path),
        );
        let raw: &RawValue = serde_json::from_str(&encoded).unwrap();
        let displayed = display_json(raw).unwrap();
        assert_eq!(displayed["text"], hash.to_string());
        assert_eq!(displayed["dependencies"][0][2], hash.to_string());
        assert_eq!(displayed["count"], 2);
        let validation = validate_json_artifact(raw).unwrap().unwrap();
        assert_eq!(validation["matched"], true);
        assert_eq!(validation["checks"][0]["probesMatched"], true);
    }
}
