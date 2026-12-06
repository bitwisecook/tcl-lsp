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

//! Typed workspace facts and validation layered on the native cache store.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use redb::{ReadableDatabase as _, ReadableTable};
use serde::{Deserialize, Serialize};

use super::{DiskIndexSeed, schema};
use crate::vfs::SourceStore;
use storage::{
    ARTIFACT_CLOCK, ARTIFACT_ORDER, ARTIFACTS, BLOBS, CONTEXTS, FILES, MAX_BLOB,
    MAX_TRANSIENT_ARTIFACT_BYTES, MAX_TRANSIENT_ARTIFACTS, META, NAMES, PINNED_ARTIFACT, SCHEMA,
    artifact_payload, bump_epoch, executable, generation, is_digest, owned_database, owned_reader,
    read_epoch, read_format, read_producer,
};
use tcl_cache as storage;

pub mod inspection;
pub use storage::{
    CacheError, CacheLimits, DropGeneration, DropReport, ExecutableCache, FORMAT_VERSION,
    IdleWrite, Probe, SavedIndexClear, build_identity, databases, digest, disabled, drop_database,
    drop_saved_indexes, inspect_producer, platform_information, producer_information, status,
    summarize,
};

/// Workspace artifact containing package-discovery results and their probes.
pub const PACKAGE_DISCOVERY: u128 = u128::from_le_bytes(*b"TCL-PKG-SCAN-001");
/// Workspace artifact containing cross-file call sites and findings.
pub const SEMANTIC_EVIDENCE: u128 = u128::from_le_bytes(*b"TCL-SEMANTICS-01");

/// Workspace artifact containing per-file compiler item trees.
/// Increment the suffix when the payload or key changes.
pub const ITEM_TREES: u128 = u128::from_le_bytes(*b"TCL-ITEM-TREE-01");

/// A cheap snapshot of the workspace records a published diagnostic can read.
/// Keep the records shared until the blocking worker fingerprints them.
pub struct DiagnosticIndexSnapshot {
    records: BTreeMap<String, std::sync::Arc<super::DocumentRecords>>,
    // Conflicting links can depend on live index order even if the two slots
    // contain identical facts across sessions.
    command_links: std::sync::Arc<std::collections::HashMap<String, String>>,
}

impl super::WorkspaceIndex {
    /// Capture the input records without walking their facts under the index lock.
    #[must_use]
    pub fn diagnostic_index_snapshot(&self) -> DiagnosticIndexSnapshot {
        DiagnosticIndexSnapshot {
            records: self
                .slots
                .iter()
                .map(|(uri, &slot)| (uri.clone(), std::sync::Arc::clone(&self.docs[slot])))
                .collect(),
            command_links: self.command_link_map(),
        }
    }
}

impl DiagnosticIndexSnapshot {
    /// Hash the ordered records independently of their in-process slot allocation.
    #[must_use]
    pub fn fingerprint(&self) -> Option<u128> {
        let mut hash = xxhash_rust::xxh3::Xxh3::new();
        for (uri, records) in &self.records {
            let facts = schema::encode_diagnostic_inputs(records)?;
            hash.update(&(uri.len() as u64).to_le_bytes());
            hash.update(uri.as_bytes());
            hash.update(&(facts.len() as u64).to_le_bytes());
            hash.update(&facts);
        }
        let links: BTreeMap<_, _> = self.command_links.iter().collect();
        hash.update(&postcard::to_allocvec(&links).ok()?);
        Some(hash.digest128())
    }
}

/// Fingerprint the workspace class oracle with the index schema's ordered
/// encoding for class methods, properties and export sets.
#[must_use]
pub fn diagnostic_class_fingerprint(
    classes: &tcl_compiler::analyser::WorkspaceClassDefs,
) -> Option<u128> {
    schema::encode_class_facts(classes).map(|bytes| digest(&bytes))
}

/// Encode the live index contribution that accompanied a full report.
#[must_use]
pub fn encode_diagnostic_seed(seed: DiskIndexSeed) -> Option<Vec<u8>> {
    let bytes = postcard::to_allocvec(&schema::SeedFacts::from_seed(seed)).ok()?;
    (bytes.len() <= MAX_BLOB).then(|| storage::compress(&bytes))
}

/// Restore the same index contribution with checked source positions.
#[must_use]
pub fn decode_diagnostic_seed(bytes: &[u8], uri: &str, len: usize) -> Option<DiskIndexSeed> {
    diagnostic_seed_facts(bytes)?.into_seed(uri, u32::try_from(len).ok()?)
}

fn diagnostic_seed_facts(bytes: &[u8]) -> Option<schema::SeedFacts> {
    let bytes = storage::decompress(bytes).ok()?;
    postcard::from_bytes(&bytes).ok()
}

/// Encode compiler findings for a verified source snapshot.
#[must_use]
pub fn encode_compiler_diagnostics(
    checks: Vec<tcl_compiler::compiler_checks::Diagnostic>,
    optimisations: Vec<tcl_compiler::optimiser::Optimisation>,
) -> Option<Vec<u8>> {
    schema::encode_compiler_diagnostics(checks, optimisations)
}

/// Read compiler findings and validate the locations against the input text.
#[must_use]
pub fn decode_compiler_diagnostics(
    bytes: &[u8],
    source_len: usize,
) -> Option<(
    Vec<tcl_compiler::compiler_checks::Diagnostic>,
    Vec<tcl_compiler::optimiser::Optimisation>,
)> {
    schema::decode_compiler_diagnostics(bytes, u32::try_from(source_len).ok()?)
}

type ItemTree = tcl_compiler::analyser::ItemTree;
type TreeLocator = (u128, u128);

enum TreeSnapshot {
    Saved(Vec<u8>),
    Computed(Arc<ItemTree>),
}

/// One startup pass's item-tree memo. Entries use independent source
/// fingerprints so one edit does not discard the rest of the project.
#[derive(Default)]
pub struct ItemTreeSnapshots {
    trees: BTreeMap<TreeLocator, (u128, TreeSnapshot)>,
    disk: BTreeMap<u128, u128>,
    dirty: bool,
}

impl ItemTreeSnapshots {
    /// Decode the bounded artifact container; each tree is checked on use.
    #[must_use]
    pub fn from_artifact(bytes: &[u8]) -> Self {
        let rows: Vec<(TreeLocator, u128, Vec<u8>)> =
            postcard::from_bytes(bytes).unwrap_or_default();
        Self {
            trees: rows
                .into_iter()
                .map(|(key, content, tree)| (key, (content, TreeSnapshot::Saved(tree))))
                .collect(),
            disk: BTreeMap::new(),
            dirty: false,
        }
    }

    /// Fingerprint the tracked inputs used by the item-tree analyser.
    #[must_use]
    pub fn key(
        &self,
        path: &str,
        source: &str,
        dialect: &str,
        factories: Option<&tcl_compiler::analyser::ClassFactoryIndex>,
    ) -> Option<(TreeLocator, u128)> {
        let path = digest(path.as_bytes());
        let text = digest(source.as_bytes());
        if self.disk.get(&path) != Some(&text) {
            return None;
        }
        let oracle = schema::encode_class_factories(factories)?;
        let mut hash = digest(dialect.as_bytes()).to_le_bytes().to_vec();
        hash.extend_from_slice(&text.to_le_bytes());
        Some(((path, digest(&oracle)), digest(&hash)))
    }

    /// Admit only text read by this startup scan. Unsaved editor buffers may
    /// contribute live analysis without entering the persisted snapshot.
    pub fn remember_disk(&mut self, path: &str, text: &str) {
        self.disk
            .insert(digest(path.as_bytes()), digest(text.as_bytes()));
    }

    /// Restore a tree for the exact text, analysis inputs, and source length.
    #[must_use]
    pub fn restore(
        &self,
        (key, content): (TreeLocator, u128),
        len: usize,
    ) -> Option<Arc<ItemTree>> {
        let (saved, snapshot) = self.trees.get(&key)?;
        if *saved != content {
            return None;
        }
        match snapshot {
            TreeSnapshot::Saved(bytes) => {
                schema::decode_item_tree(bytes, u32::try_from(len).ok()?).map(Arc::new)
            }
            TreeSnapshot::Computed(tree) => Some(Arc::clone(tree)),
        }
    }

    /// Retain the result for idle encoding while the enclosing scan is valid.
    pub fn insert(&mut self, (key, content): (TreeLocator, u128), tree: Arc<ItemTree>) {
        self.dirty = true;
        self.trees
            .insert(key, (content, TreeSnapshot::Computed(tree)));
    }

    /// Encode only when new or invalidated trees were computed.
    #[must_use]
    pub fn encode(self) -> Option<Vec<u8>> {
        if !self.dirty {
            return None;
        }
        let mut rows = Vec::new();
        let mut total = 0usize;
        for (key, (content, snapshot)) in self.trees {
            if !self.disk.contains_key(&key.0) {
                continue;
            }
            let bytes = match snapshot {
                TreeSnapshot::Saved(bytes) => bytes,
                TreeSnapshot::Computed(tree) => {
                    schema::encode_item_tree(Arc::unwrap_or_clone(tree))?
                }
            };
            total = total.saturating_add(bytes.len()).saturating_add(64);
            if total > MAX_BLOB {
                break;
            }
            rows.push((key, content, bytes));
        }
        postcard::to_allocvec(&rows).ok()
    }
}

/// Whether to compare this hit against a fresh analysis.
#[must_use]
pub fn verify_this(key: &str) -> bool {
    match std::env::var("TCL_LSP_INDEX_VERIFY").as_deref() {
        // registry-axis-ok: irreducible — index verification mode; until never
        Ok("all") => true,
        Ok("sample") => digest(key.as_bytes()).is_multiple_of(100),
        _ => false,
    }
}

/// Compare standalone snapshots without their database placement or revision.
#[must_use]
pub fn same_facts(left: &DiskIndexSeed, right: &DiskIndexSeed) -> bool {
    let encode =
        |seed: &DiskIndexSeed| postcard::to_allocvec(&schema::SeedFacts::from_seed(seed.clone()));
    match (encode(left), encode(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn registry() -> Result<&'static [u8], CacheError> {
    static REGISTRY: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            let collect = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
                let mut tracer =
                    serde_reflection::Tracer::new(serde_reflection::TracerConfig::default());
                schema::trace(&mut tracer)?;
                tracer.trace_simple_type::<FileRow>()?;
                tracer.trace_simple_type::<Probe>()?;
                Ok(serde_json::to_vec(&tracer.registry()?)?)
            };
            collect().map_err(|err| err.to_string())
        })
        .as_deref()
        .map_err(|err| err.clone().into())
}

/// Producer of the native workspace fact layouts.
pub enum WorkspaceFormat {}

impl storage::CacheFormat for WorkspaceFormat {
    type Layout = schema::SeedLayout;

    fn schema() -> Result<&'static [u8], CacheError> {
        registry()
    }
}

impl storage::FileLayout for schema::SeedLayout {
    fn live_blobs(&self, live: &mut std::collections::BTreeSet<u128>) {
        live.extend(self.chunks.iter().filter_map(|chunk| chunk.blob));
    }
}

type FileRow = storage::FileRow<schema::SeedLayout>;

/// Typed pre-encoded workspace data for the idle writer.
pub type Entry = storage::Entry<schema::SeedLayout>;

/// Encode a disk-only seed from the analyser into a workspace cache row.
pub trait EncodeEntry: Sized {
    /// Oversized facts are analysed fresh on the next run.
    #[must_use]
    fn encode(
        seed: &DiskIndexSeed,
        source: &str,
        source_hash: u128,
        context: u128,
        probes: Vec<Probe>,
    ) -> Option<Self>;
}

impl EncodeEntry for Entry {
    fn encode(
        seed: &DiskIndexSeed,
        source: &str,
        source_hash: u128,
        context: u128,
        probes: Vec<Probe>,
    ) -> Option<Self> {
        let (mut layout, chunks) =
            schema::SeedFacts::from_seed(seed.clone()).into_chunks(source)?;
        let mut compressed = BTreeMap::new();
        for (location, facts) in layout.chunks.iter_mut().zip(chunks) {
            if facts.is_empty() {
                continue;
            }
            let bytes = postcard::to_allocvec(&facts).ok()?;
            if bytes.len() > MAX_BLOB {
                return None;
            }
            let hash = digest(&bytes);
            location.blob = Some(hash);
            compressed
                .entry(hash)
                .or_insert_with(|| storage::compress(&bytes));
        }
        let names = seed
            .records
            .procs
            .iter()
            .map(|record| &record.qualified_name)
            .chain(
                seed.records
                    .classes
                    .iter()
                    .map(|record| &record.qualified_name),
            )
            .chain(
                seed.records
                    .variables
                    .iter()
                    .map(|record| &record.qualified_name),
            )
            .chain(
                seed.records
                    .defined_symbols
                    .iter()
                    .map(|record| &record.qualified_name),
            )
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        Some(storage::Entry::new(
            FileRow {
                content: source_hash,
                context,
                probes,
                layout,
                names,
            },
            compressed,
        ))
    }
}

/// Why a disk entry was unavailable for reuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Miss {
    /// The previous scan had no facts for this file.
    Absent,
    /// The source bytes changed.
    ContentChanged,
    /// The resolved inputs changed.
    ContextChanged,
    /// A read or a previously missing input changed.
    ProbeChanged,
    /// The row or blob failed validation.
    Corrupt,
    /// A verification analysis differed from decoded facts.
    VerifyMismatch,
}

/// Validated writer for saved workspace and library facts.
pub type IndexCache = storage::IndexCache<WorkspaceFormat>;

/// Read-only database for workspace, library, and executable records.
pub type IndexReader = storage::IndexReader<WorkspaceFormat>;

/// Restore typed workspace and library snapshots from a native cache.
pub trait RestoreIndex {
    /// Restore a row after checking the effective source, context and probes.
    ///
    /// # Errors
    /// Returns the reason the row could not be reused.
    fn restore(
        &self,
        key: &str,
        uri: &str,
        source: &str,
        source_hash: u128,
        context: u128,
        store: &dyn SourceStore,
    ) -> Result<DiskIndexSeed, Miss>;
}

macro_rules! restore_index {
    ($($database:ty),+) => {$ (
        impl RestoreIndex for $database {
            fn restore(&self, key: &str, uri: &str, source: &str, source_hash: u128, context: u128,
                store: &dyn SourceStore) -> Result<DiskIndexSeed, Miss> {
                restore_row(&self.begin_read().map_err(|_| Miss::Corrupt)?,
                    key, uri, source, source_hash, context, store)
            }
        }
    )+};
}
restore_index!(IndexReader, IndexCache);

fn restore_row(
    read: &redb::ReadTransaction,
    key: &str,
    uri: &str,
    source: &str,
    source_hash: u128,
    context: u128,
    store: &dyn SourceStore,
) -> Result<DiskIndexSeed, Miss> {
    use redb::TableError::TableDoesNotExist;
    let files = read.open_table(FILES).map_err(|err| {
        if matches!(err, TableDoesNotExist(_)) {
            Miss::Absent
        } else {
            Miss::Corrupt
        }
    })?;
    let file = files
        .get(key)
        .map_err(|_| Miss::Corrupt)?
        .ok_or(Miss::Absent)?;
    let row = FileRow::decode(file.value()).map_err(|_| Miss::Corrupt)?;
    if row.content != source_hash {
        return Err(Miss::ContentChanged);
    }
    if row.context != context {
        return Err(Miss::ContextChanged);
    }
    if !row
        .probes
        .iter()
        .all(|probe| match store.read(probe.path()) {
            Ok(bytes) => probe.hash() == Some(digest(&bytes)),
            Err(error) => error.kind() == io::ErrorKind::NotFound && probe.hash().is_none(),
        })
    {
        return Err(Miss::ProbeChanged);
    }
    let blobs = read.open_table(BLOBS).map_err(|_| Miss::Corrupt)?;
    let facts = decode_seed(row.layout, &blobs).map_err(|_| Miss::Corrupt)?;
    let len = u32::try_from(source.len()).map_err(|_| Miss::Corrupt)?;
    facts.into_seed(uri, len).ok_or(Miss::Corrupt)
}

fn decode_seed(
    layout: schema::SeedLayout,
    blobs: &impl ReadableTable<u128, &'static [u8]>,
) -> Result<schema::SeedFacts, CacheError> {
    let mut chunks = Vec::new();
    for location in &layout.chunks {
        let facts = if let Some(hash) = location.blob {
            let value = blobs.get(hash)?.ok_or("missing index blob")?;
            storage::decode_blob(value.value(), hash)?
        } else {
            schema::ChunkFacts::default()
        };
        chunks.push(facts);
    }
    schema::SeedFacts::from_chunks(layout, chunks).ok_or_else(|| "invalid chunk placement".into())
}

/// Inspect an owned cache using one read transaction.
///
/// # Errors
///
/// Returns an error for a foreign database or unreadable rows.
pub fn inspect(path: &Path, with_facts: bool) -> Result<serde_json::Value, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let meta = read.open_table(META)?;
    let stored_schema = read.open_table(SCHEMA)?;
    let registry = stored_schema.get("registry")?.ok_or("missing schema")?;
    if with_facts {
        read_producer(&meta)?;
        if meta.get("format")?.is_some() && read_format(&meta) != Some(FORMAT_VERSION) {
            return Err("unrecognised index format".into());
        }
        let checksum = digest(registry.value()).to_le_bytes();
        if meta
            .get("schema")?
            .is_none_or(|value| value.value() != checksum)
        {
            return Err("index schema checksum does not match".into());
        }
    }
    let registry: serde_json::Value = serde_json::from_slice(registry.value())?;
    let mut artifacts = BTreeMap::new();
    let mut executable_artifacts = 0;
    let mut evaluated_artifacts = 0;
    if let Ok(table) = read.open_table(ARTIFACTS) {
        for entry in table.iter()? {
            let (key, row) = entry?;
            executable_artifacts += usize::from(executable::is_executable(row.value()));
            evaluated_artifacts +=
                usize::from(executable::kind(row.value()) == Some(executable::Kind::Evaluation));
            if with_facts {
                let payload = artifact_payload(key.value(), row.value())
                    .ok_or("invalid index artifact checksum")?;
                if !executable::verified_if_executable(key.value(), payload) {
                    return Err("invalid executable index artifact authentication".into());
                }
            }
            artifacts.insert(
                format!("{:032x}", key.value()),
                row.value().len().saturating_sub(16),
            );
        }
    }
    let mut contexts = BTreeMap::new();
    if let Ok(table) = read.open_table(CONTEXTS) {
        for item in table.iter()? {
            let (key, value) = item?;
            contexts.insert(
                format!("{:032x}", key.value()),
                serde_json::from_str::<serde_json::Value>(value.value())?,
            );
        }
    }
    let mut rows = BTreeMap::new();
    if let Ok(files) = read.open_table(FILES) {
        let blobs = read.open_table(BLOBS)?;
        for pair in files.iter()? {
            let (key, value) = pair?;
            let file = FileRow::decode(value.value())?;
            let facts = if with_facts {
                Some(decode_seed(file.layout, &blobs)?)
            } else {
                None
            };
            rows.insert(
                key.value().to_owned(),
                serde_json::json!({
                    "content": format!("{:032x}", file.content),
                    "context": format!("{:032x}", file.context),
                    "probes": file.probes,
                    "facts": facts,
                }),
            );
        }
    }
    Ok(serde_json::json!({
        "database": path.to_string_lossy(),
        "bytes": fs::metadata(path)?.len(),
        "dropEpoch": read_epoch(&meta),
        "formatVersion": read_format(&meta),
        "artifacts": artifacts,
        "executableArtifacts": executable_artifacts,
        "evaluatedArtifacts": evaluated_artifacts,
        "schema": registry,
        "contexts": contexts,
        "files": rows,
    }))
}

/// Fetch cached definitions of a qualified name through the name index.
///
/// # Errors
///
/// Returns an error for an unreadable database or corrupt entry.
pub fn show(path: &Path, name: &str) -> Result<Vec<serde_json::Value>, CacheError> {
    use redb::ReadableMultimapTable as _;
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let names = match read.open_multimap_table(NAMES) {
        Ok(names) => names,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let files = read.open_table(FILES)?;
    let blobs = read.open_table(BLOBS)?;
    let mut results = Vec::new();
    for key in names.get(name)? {
        let key = key?;
        if let Some(value) = files.get(key.value())? {
            let row = FileRow::decode(value.value())?;
            let data = serde_json::to_value(decode_seed(row.layout, &blobs)?)?;
            if let Some(records) = data["records"].as_object() {
                for item in ["procs", "classes", "variables", "defined_symbols"]
                    .iter()
                    .filter_map(|field| records.get(*field)?.as_array())
                    .flatten()
                {
                    if item["qualified_name"].as_str() == Some(name) {
                        results.push(serde_json::json!({"file": key.value(), "fact": item}));
                    }
                }
            }
        }
    }
    Ok(results)
}

/// Remove orphaned blobs and compact a workspace database.
///
/// # Errors
/// Returns ownership, storage, and maintenance errors.
pub fn compact_database(path: &Path) -> Result<(), CacheError> {
    storage::compact_database::<WorkspaceFormat>(path)
}

/// Apply the session cache limits during an idle turn.
pub fn maintain_while_idle(path: &Path, limits: CacheLimits, allowed: impl Fn() -> bool) {
    storage::maintain_while_idle::<WorkspaceFormat>(path, limits, allowed);
}

/// Reclaim orphaned fact blobs during an idle turn.
pub fn sweep_while_idle(path: &Path, allowed: impl Fn() -> bool) {
    storage::sweep_while_idle::<WorkspaceFormat>(path, allowed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vfs::NativeStore;
    use std::path::PathBuf;
    use storage::recovery_path;
    use tcl_compiler::analyser::Analyser;

    pub(super) struct TemporaryDirectory(pub(super) PathBuf);

    impl TemporaryDirectory {
        pub(super) fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "tcl-index-core-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TemporaryDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn cached_chunks_round_trip_and_clear_invalidates_an_inflight_writer() {
        let temp = TemporaryDirectory::new();
        let path = temp.0.join("test.redb");
        let db = IndexCache::open(&path).unwrap();
        let uri = "file:///project/main.tcl";
        let text = "namespace eval ::scope {\n  proc greet {arg} {puts $arg}\n}\n\
            oo::class create ::scope::Button {method click {} {::scope::greet hi}}\n\
            package require -exact test 9.0\nsource -encoding utf-8 other.tcl\n";
        let seed = DiskIndexSeed::from_analysis(
            uri,
            Analyser::new().analyse_for_workspace_index(text, "tcl9.0"),
        );
        let content = digest(text.as_bytes());
        let entry = || Entry::encode(&seed, text, content, 0, Vec::new()).unwrap();
        let write = || {
            db.write(&BTreeMap::from([(uri.to_owned(), entry())]), None)
                .unwrap();
        };
        write();

        let restored = db
            .restore(uri, uri, text, content, 0, &NativeStore)
            .unwrap();
        assert!(same_facts(&seed, &restored));
        assert!(matches!(
            db.restore(uri, uri, text, content, 1, &NativeStore),
            Err(Miss::ContextChanged)
        ));
        let raw = owned_database(&path).unwrap();
        let txn = raw.begin_write().unwrap();
        {
            let mut blobs = txn.open_table(BLOBS).unwrap();
            let key = blobs.first().unwrap().unwrap().0.value();
            blobs.insert(key, b"damaged".as_slice()).unwrap();
        }
        txn.commit().unwrap();
        assert!(matches!(
            db.restore(uri, uri, text, content, 0, &NativeStore),
            Err(Miss::Corrupt)
        ));
        write();
        assert!(db.restore(uri, uri, text, content, 0, &NativeStore).is_ok());
        assert!(inspect(&path, true).is_ok());

        drop_database(&path).unwrap();
        write();
        assert!(matches!(
            db.restore(uri, uri, text, content, 0, &NativeStore),
            Err(Miss::Absent)
        ));
        drop(db);
        let db = IndexCache::open(&path).unwrap();
        db.write(&BTreeMap::from([(uri.to_owned(), entry())]), None)
            .unwrap();
        assert!(db.restore(uri, uri, text, content, 0, &NativeStore).is_ok());
    }

    #[test]
    fn drop_leaves_foreign_and_corrupt_files_untouched() {
        let temp = TemporaryDirectory::new();
        let foreign = temp.0.join("foreign.redb");
        let db = builder().create(&foreign).unwrap();
        let txn = db.begin_write().unwrap();
        let secret = TableDefinition::<&str, &str>::new("data");
        txn.open_table(secret)
            .unwrap()
            .insert("key", "value")
            .unwrap();
        txn.commit().unwrap();
        drop(db);
        assert!(IndexCache::open(&foreign).is_err());
        assert!(drop_database(&foreign).is_err());
        let db = builder().open(&foreign).unwrap();
        let read = db.begin_read().unwrap();
        assert_eq!(
            read.open_table(secret)
                .unwrap()
                .get("key")
                .unwrap()
                .unwrap()
                .value(),
            "value"
        );

        let corrupt = temp.0.join("corrupt.redb");
        fs::write(&corrupt, b"broken database").unwrap();
        assert!(IndexCache::open(&corrupt).is_err());
        assert!(drop_database(&corrupt).is_err());
        assert_eq!(fs::read(corrupt).unwrap(), b"broken database");
    }

    #[test]
    fn interrupted_replacement_keeps_previous_rows_and_replacement_retires_old_writers() {
        let temp = TemporaryDirectory::new();
        let path = temp.0.join("test.redb");
        let previous = IndexCache::open(&path).unwrap();
        let replacement = IndexCache::open(&path).unwrap();
        let uri = "file:///project/main.tcl";
        let entry = |text: &str| {
            let seed = DiskIndexSeed::from_analysis(
                uri,
                Analyser::new().analyse_for_workspace_index(text, "tcl9.0"),
            );
            BTreeMap::from([(
                uri.to_owned(),
                Entry::encode(&seed, text, digest(text.as_bytes()), 0, Vec::new()).unwrap(),
            )])
        };
        let old = "proc old {} {}";
        let new = "proc new {} {}";
        previous.write(&entry(old), None).unwrap();
        let checks = std::cell::Cell::new(0);
        assert!(
            !replacement
                .write_scan(&entry(new), None, true, None, || {
                    let current = checks.get();
                    checks.set(current + 1);
                    current < 2
                })
                .unwrap()
        );
        assert!(
            previous
                .restore(uri, uri, old, digest(old.as_bytes()), 0, &NativeStore)
                .is_ok()
        );
        assert!(
            replacement
                .write_scan(&entry(new), None, true, None, || true)
                .unwrap()
        );
        assert!(
            !previous
                .write_scan(&entry(old), None, false, None, || true)
                .unwrap()
        );
        assert!(
            replacement
                .restore(uri, uri, new, digest(new.as_bytes()), 0, &NativeStore)
                .is_ok()
        );
    }

    #[test]
    fn recovery_reopens_after_the_first_replacement_is_also_damaged() {
        let temp = TemporaryDirectory::new();
        let path = temp.0.join("test.redb");
        fs::write(&path, b"broken primary").unwrap();
        let (replacement, recovery) = IndexCache::open_recovering(&path).unwrap();
        assert!(recovery.is_some());
        drop(replacement);
        let first = recovery_path(&path, &path);
        fs::write(&first, b"broken replacement").unwrap();
        let (next, recovery) = IndexCache::open_recovering(&path).unwrap();
        assert!(recovery.is_some());
        drop(next);
        assert_eq!(fs::read(&path).unwrap(), b"broken primary");
        assert!(!first.exists());
        assert!(was_retired(&first));
        let reader = IndexReader::open(&path).unwrap();
        assert_eq!(reader.path(), recovery_path(&path, &first));
    }
}
