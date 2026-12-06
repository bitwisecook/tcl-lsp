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

//! On-demand index browsing. Readers hold a snapshot only for one request.

use std::collections::BTreeSet;
use std::io::Read as _;

use redb::{ReadableMultimapTable as _, ReadableTableMetadata as _};
use serde_json::{Value, json};

use super::*;

const PAGE_SIZE: usize = 100;
const VALIDATION_BYTES: u64 = 128 * 1024 * 1024;

/// Selects which kind of saved record to inspect.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Table {
    /// Source file facts, including alternate loader views.
    Files,
    /// Saved analysis configuration and package context.
    Contexts,
    /// Compiler, diagnostics, discovery and runtime artifacts.
    Artifacts,
}

/// One page of saved record keys.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// Matching keys in storage order.
    pub keys: Vec<String>,
    /// Human-readable kinds for artifact records.
    pub labels: BTreeMap<String, &'static str>,
    /// Continue after this key to fetch the next page.
    pub next: Option<String>,
}

/// Match a query as a case-insensitive subsequence.
#[must_use]
pub fn fuzzy_match(label: &str, query: &str) -> bool {
    let mut label = label.chars().flat_map(char::to_lowercase);
    query
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .all(|ch| label.any(|candidate| candidate == ch))
}

/// Describe the same database retention inputs used by the idle sweep.
///
/// # Errors
/// Returns an error when the database has moved or cannot be read.
pub fn database(path: &Path) -> Result<Value, CacheError> {
    let mut data = summarize(path)?;
    data["eviction"] = storage::eviction(path)?;
    Ok(data)
}

/// Fetch a page without reading unrelated record data.
///
/// # Errors
/// Returns a storage error or an invalid continuation key.
pub fn page(
    path: &Path,
    table: Table,
    after: Option<&str>,
    query: &str,
) -> Result<Page, CacheError> {
    use std::ops::Bound::{Excluded, Unbounded};

    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let mut keys = Vec::new();
    let mut labels = BTreeMap::new();
    if matches!(table, Table::Files) {
        if let Some(files) = optional_table(read.open_table(FILES))? {
            let lower = after.map_or(Unbounded, Excluded);
            for item in files.range((lower, Unbounded))? {
                let (key, _) = item?;
                if fuzzy_match(key.value(), query) {
                    keys.push(key.value().to_owned());
                    if keys.len() > PAGE_SIZE {
                        break;
                    }
                }
            }
        }
    } else {
        let lower = after
            .map(parse_key)
            .transpose()?
            .map_or(Unbounded, Excluded);
        if matches!(table, Table::Artifacts) {
            let producer = read_producer(&read.open_table(META)?)?.unwrap_or_default();
            if let Some(rows) = optional_table(read.open_table(ARTIFACTS))? {
                for item in rows.range((lower, Unbounded))? {
                    let (key, row) = item?;
                    let raw_key = key.value();
                    let key = format!("{raw_key:032x}");
                    let label = artifact_label(&producer, raw_key, row.value());
                    if fuzzy_match(&key, query) || fuzzy_match(label, query) {
                        if keys.len() == PAGE_SIZE {
                            return Ok(Page {
                                next: keys.last().cloned(),
                                keys,
                                labels,
                            });
                        }
                        labels.insert(key.clone(), label);
                        keys.push(key);
                    }
                }
            }
        } else if let Some(rows) = optional_table(read.open_table(CONTEXTS))? {
            for item in rows.range((lower, Unbounded))? {
                let (key, _) = item?;
                let key = format!("{:032x}", key.value());
                if fuzzy_match(&key, query) {
                    keys.push(key);
                    if keys.len() > PAGE_SIZE {
                        break;
                    }
                }
            }
        }
    }
    let next = if keys.len() > PAGE_SIZE {
        keys.pop();
        keys.last().cloned()
    } else {
        None
    };
    Ok(Page { keys, labels, next })
}

fn artifact_label(producer: &Value, key: u128, row: &[u8]) -> &'static str {
    match executable::kind(row) {
        Some(executable::Kind::Evaluation) => "Evaluated SpecTcl",
        Some(executable::Kind::Code) if producer["source"]["namespace"] == "vm.library" => {
            "VM library bytecode"
        }
        Some(executable::Kind::Code) if producer["source"]["namespace"] == "vm.warmup" => {
            "VM warmup bytecode"
        }
        Some(executable::Kind::Code)
            if producer["source"]["namespace"] == "spectcl.evaluated"
                || producer["source"]["namespace"] == "spectcl.hooks" =>
        {
            "Compiled SpecTcl bytecode"
        }
        Some(executable::Kind::Code) => "Compiled bytecode",
        None => match key {
            ITEM_TREES => "Compiler item trees",
            PACKAGE_DISCOVERY => "Package discovery",
            SEMANTIC_EVIDENCE => "Cross-file evidence",
            _ if row.starts_with(b"[") => "Saved diagnostics",
            _ if row.starts_with(b"{") => "Open-tab facts",
            _ => "Artifact",
        },
    }
}

fn optional_table<T>(result: Result<T, redb::TableError>) -> Result<Option<T>, CacheError> {
    match result {
        Ok(table) => Ok(Some(table)),
        Err(redb::TableError::TableDoesNotExist(_)) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn parse_key(key: &str) -> Result<u128, CacheError> {
    if !is_digest(key) {
        return Err("invalid index record key".into());
    }
    Ok(u128::from_str_radix(key, 16)?)
}

fn checked_schema(read: &redb::ReadTransaction) -> Result<(), CacheError> {
    let meta = read.open_table(META)?;
    let schema = read.open_table(SCHEMA)?;
    let registry = schema.get("registry")?.ok_or("missing index schema")?;
    if read_format(&meta) == Some(FORMAT_VERSION)
        && meta
            .get("schema")?
            .is_some_and(|schema| schema.value() == digest(registry.value()).to_le_bytes())
        && registry.value() == super::registry()?
    {
        Ok(())
    } else {
        Err("index records use another schema or have damaged metadata".into())
    }
}

/// Read one cached file and its decoded facts, plus a link to the context.
///
/// # Errors
/// Returns an error for missing records or invalid checksums or encodings.
pub fn file(path: &Path, key: &str) -> Result<Value, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    checked_schema(&read)?;
    let files = read.open_table(FILES)?;
    let row = files.get(key)?.ok_or("file record no longer exists")?;
    let file = FileRow::decode(row.value())?;
    let facts = decode_seed(file.layout, &read.open_table(BLOBS)?)?;
    Ok(json!({
        "key": key,
        "revision": format!("{:032x}", digest(row.value())),
        "bytes": row.value().len(),
        "content": format!("{:032x}", file.content),
        "context": format!("{:032x}", file.context),
        "probes": file.probes,
        "names": file.names,
        "facts": facts,
        "eviction": {"policy": "database", "database": storage::eviction(path)?},
    }))
}

/// Read the saved package and analysis configuration for a context key.
///
/// # Errors
/// Returns a storage error or a missing context.
pub fn context(path: &Path, key: &str) -> Result<Value, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let table = read.open_table(CONTEXTS)?;
    let row = table
        .get(parse_key(key)?)?
        .ok_or("context no longer exists")?;
    Ok(json!({
        "inputs": serde_json::from_str::<Value>(row.value())?,
        "eviction": {"policy": "database", "database": storage::eviction(path)?},
    }))
}

/// Return the only saved workspace input record when it is unambiguous.
///
/// # Errors
/// Returns a storage error if the database cannot be read.
pub fn only_context(path: &Path) -> Result<Option<String>, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let Some(table) = optional_table(read.open_table(CONTEXTS))? else {
        return Ok(None);
    };
    if table.len()? != 1 {
        return Ok(None);
    }
    Ok(table
        .first()?
        .map(|(key, _)| format!("{:032x}", key.value())))
}

/// Return the exact stored file keys sharing one analysis context.
///
/// # Errors
/// Returns a storage error or an invalid context key.
pub fn context_files(path: &Path, key: &str) -> Result<Vec<String>, CacheError> {
    let context = parse_key(key)?;
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let Some(files) = optional_table(read.open_table(FILES))? else {
        return Ok(Vec::new());
    };
    let mut keys = Vec::new();
    for row in files.iter()? {
        let (key, value) = row?;
        if FileRow::decode(value.value()).is_ok_and(|file| file.context == context) {
            keys.push(key.value().to_owned());
        }
    }
    Ok(keys)
}

/// Check a batch of exact file keys in a single read snapshot.
///
/// # Errors
/// Returns a storage error if the database cannot be read.
pub fn present_files(path: &Path, keys: &BTreeSet<String>) -> Result<BTreeSet<String>, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let Some(files) = optional_table(read.open_table(FILES))? else {
        return Ok(BTreeSet::new());
    };
    let mut present = BTreeSet::new();
    for key in keys {
        if files.get(key.as_str())?.is_some() {
            present.insert(key.clone());
        }
    }
    Ok(present)
}

/// Enumerate stored file keys without decoding file facts.
///
/// # Errors
/// Returns a storage error if the database cannot be read.
pub fn file_keys(path: &Path) -> Result<Vec<String>, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let Some(files) = optional_table(read.open_table(FILES))? else {
        return Ok(Vec::new());
    };
    files
        .iter()?
        .map(|row| {
            row.map(|(key, _)| key.value().to_owned())
                .map_err(Into::into)
        })
        .collect()
}

pub(super) fn definition_fields(
    facts: &Value,
) -> impl Iterator<Item = (&'static str, usize, &Value)> {
    ["procs", "classes", "variables", "defined_symbols"]
        .into_iter()
        .flat_map(move |field| {
            facts["records"][field]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .map(move |(index, row)| (field, index, row))
        })
}

/// Exact saved definition field for a qualified command.
pub struct DefinitionSite {
    /// Name used to query the index.
    pub name: String,
    /// File key, including any alternate loader view.
    pub key: String,
    /// JSON Pointer into the decoded file record.
    pub property: String,
}

/// Read only the saved facts that the name index selects.
///
/// # Errors
/// Returns a storage error or a decoding error for a selected file.
pub fn command_definition_sites(
    path: &Path,
    names: &BTreeSet<&str>,
) -> Result<Vec<DefinitionSite>, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let table = match read.open_multimap_table(NAMES) {
        Ok(table) => table,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut keys = BTreeMap::<String, BTreeSet<&str>>::new();
    for &name in names {
        for key in table.get(name)? {
            keys.entry(key?.value().to_owned())
                .or_default()
                .insert(name);
        }
    }
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    checked_schema(&read)?;
    let files = read.open_table(FILES)?;
    let blobs = read.open_table(BLOBS)?;
    let mut sites = Vec::new();
    for (key, names) in keys {
        let Some(row) = files.get(key.as_str())? else {
            continue;
        };
        let file = FileRow::decode(row.value())?;
        let data = serde_json::to_value(decode_seed(file.layout, &blobs)?)?;
        for (field, index, row) in definition_fields(&data) {
            // registry-axis-ok: irreducible — decoded record fields for callable definitions; until never
            if matches!(field, "procs" | "classes")
                && let Some(name) = row["qualified_name"]
                    .as_str()
                    .filter(|name| names.contains(name))
            {
                sites.push(DefinitionSite {
                    name: name.to_owned(),
                    key: key.clone(),
                    property: format!("/facts/records/{field}/{index}/qualified_name"),
                });
            }
        }
    }
    Ok(sites)
}

/// A validated artifact ready for inspection by its owning layer.
pub struct Artifact {
    /// Record properties and the active retention policy.
    pub details: Value,
    /// Payload after checking the row checksum and any executable signature.
    pub payload: Vec<u8>,
    /// Whether the payload was locally authenticated.
    pub authenticated: bool,
    /// Original source digest stored in an authenticated envelope.
    pub source_digest: Option<u128>,
}

/// Read and validate an artifact without loading it into the VM.
///
/// # Errors
/// Returns an error for absent records, corrupt bytes or a failed signature.
pub fn artifact(path: &Path, key: &str) -> Result<Artifact, CacheError> {
    let key = parse_key(key)?;
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let artifacts = read.open_table(ARTIFACTS)?;
    let row = artifacts.get(key)?.ok_or("artifact no longer exists")?;
    let payload = artifact_payload(key, row.value()).ok_or("invalid artifact checksum")?;
    let authenticated = executable::is_executable(payload);
    let (source_digest, payload) = if authenticated {
        let verified =
            executable::verify(key, payload).ok_or("invalid executable artifact authentication")?;
        (Some(verified.source_digest), verified.bytes)
    } else {
        (None, payload)
    };
    let position = optional_table(read.open_table(ARTIFACT_ORDER))?
        .map(|table| table.get(key).map(|row| row.map(|row| row.value())))
        .transpose()?
        .flatten();
    let meta = read.open_table(META)?;
    let producer = read_producer(&meta)?.unwrap_or_default();
    let clock = meta
        .get(ARTIFACT_CLOCK)?
        .and_then(|row| row.value().try_into().ok())
        .map_or(0, u64::from_le_bytes);
    Ok(Artifact {
        details: json!({
            "key": format!("{key:032x}"),
            "revision": format!("{:032x}", digest(row.value())),
            "bytes": row.value().len(),
            "authenticated": authenticated,
            "sourceDigest": source_digest.map(|hash| format!("{hash:032x}")),
            "kind": artifact_label(&producer, key, row.value()),
            "eviction": {
                "policy": match position {
                    Some(PINNED_ARTIFACT) => "shared",
                    Some(_) => "artifact",
                    None => "database",
                },
                "writeOrder": position.filter(|order| *order != PINNED_ARTIFACT),
                "latestWrite": clock,
                "maxRecords": MAX_TRANSIENT_ARTIFACTS,
                "maxBytes": MAX_TRANSIENT_ARTIFACT_BYTES,
                "database": storage::eviction(path)?,
            },
        }),
        payload: payload.to_vec(),
        authenticated,
        source_digest,
    })
}

/// Read a saved source or sidecar within the inspector's validation budget.
///
/// # Errors
/// Returns an error when the live file is unavailable or exceeds the budget.
pub fn bounded_read(path: &Path) -> io::Result<Vec<u8>> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() || metadata.len() > VALIDATION_BYTES {
        return Err(io::Error::other("source is not a bounded regular file"));
    }
    let file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(VALIDATION_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > VALIDATION_BYTES {
        return Err(io::Error::other("source exceeded the validation limit"));
    }
    Ok(bytes)
}

/// Compare an artifact's declared source digest with the file on disk.
#[must_use]
pub fn source_matches(path: &Path, hash: u128) -> bool {
    bounded_read(path).is_ok_and(|bytes| digest(&bytes) == hash)
}

/// Verify a file record, its fact blobs, and its captured disk inputs.
///
/// # Errors
/// Returns an error for a missing or corrupt saved record.
pub fn validate_file(path: &Path, key: &str, source: &Path) -> Result<Value, CacheError> {
    let record = file(path, key)?;
    let stored = record["content"].as_str().ok_or("missing source digest")?;
    let source_matches = source_matches(source, parse_key(stored)?);
    let probes: Vec<Probe> = serde_json::from_value(record["probes"].clone())?;
    let checks: Vec<_> = probes
        .into_iter()
        .map(|probe| {
            let observed = match bounded_read(probe.path()) {
                Ok(bytes) => Some(Some(digest(&bytes))),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Some(None),
                Err(_) => None,
            };
            json!({"path": probe.path(), "matched": observed == Some(probe.hash())})
        })
        .collect();
    let matched = source_matches && checks.iter().all(|probe| probe["matched"] == true);
    Ok(json!({
        "matched": matched,
        "source": source,
        "sourceMatched": source_matches,
        "probes": checks,
    }))
}

/// Drop a single source row or artifact and fence queued writes.
///
/// # Errors
/// Returns an error for a busy database, a stale selection or a foreign cache.
pub fn drop_entry(
    path: &Path,
    table: Table,
    key: &str,
    expected_epoch: u64,
    revision: &str,
) -> Result<(), CacheError> {
    if matches!(table, Table::Contexts) {
        return Err("contexts are retained by their referring file records".into());
    }
    let revision = parse_key(revision)?;
    let root = generation::database_root(path);
    let _fence = generation::lock_exclusive(root)?;
    let db = owned_database(path)?;
    let txn = db.try_begin_write()?;
    {
        let mut meta = txn.open_table(META)?;
        if read_epoch(&meta) != expected_epoch {
            return Err("index changed since selection; refresh and try again".into());
        }
        match table {
            Table::Files => {
                let mut files = txn.open_table(FILES)?;
                let row = files.remove(key)?.ok_or("file record no longer exists")?;
                if digest(row.value()) != revision {
                    return Err("file record changed since selection".into());
                }
                let row = FileRow::decode(row.value())?;
                let mut names = txn.open_multimap_table(NAMES)?;
                for name in row.names {
                    names.remove(name.as_str(), key)?;
                }
            }
            Table::Artifacts => {
                let key = parse_key(key)?;
                let mut artifacts = txn.open_table(ARTIFACTS)?;
                let row = artifacts.remove(key)?.ok_or("artifact no longer exists")?;
                if digest(row.value()) != revision {
                    return Err("artifact changed since selection".into());
                }
                txn.open_table(ARTIFACT_ORDER)?.remove(key)?;
            }
            Table::Contexts => unreachable!(),
        }
        bump_epoch(&mut meta)?;
    }
    generation::publish(root)?;
    txn.commit()?;
    Ok(())
}

/// Decode the facts associated with an open-tab or diagnostic artifact.
///
/// # Errors
/// Returns an error for an invalid seed encoding.
pub fn diagnostic_seed(bytes: &[u8]) -> Result<Value, CacheError> {
    let facts = super::diagnostic_seed_facts(bytes).ok_or("invalid diagnostic seed")?;
    Ok(serde_json::to_value(facts)?)
}

/// Find saved artifact keys associated with a file in this database.
///
/// # Errors
/// Reports storage errors encountered while checking the keys.
pub fn present_artifacts(path: &Path, keys: &[u128]) -> Result<Vec<bool>, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let table = optional_table(read.open_table(ARTIFACTS))?;
    match table {
        Some(table) => keys
            .iter()
            .map(|key| Ok(table.get(*key)?.is_some()))
            .collect(),
        None => Ok(vec![false; keys.len()]),
    }
}

/// Inspect saved compiler item trees, using the same schema as restoration.
///
/// # Errors
/// Returns an error when the item container or a saved tree is damaged.
pub fn item_trees(bytes: &[u8]) -> Result<Value, CacheError> {
    let rows: Vec<(TreeLocator, u128, Vec<u8>)> = postcard::from_bytes(bytes)?;
    let records = rows
        .into_iter()
        .map(|((source, context), content, bytes)| {
            Ok(json!({
                "source": format!("{source:032x}"),
                "context": format!("{context:032x}"),
                "content": format!("{content:032x}"),
                "tree": schema::inspect_item_tree(&bytes)?,
            }))
        })
        .collect::<Result<Vec<_>, CacheError>>()?;
    Ok(json!(records))
}
