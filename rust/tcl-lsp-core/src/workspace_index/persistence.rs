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

//! Disposable, transactional storage for disk-backed workspace facts.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use redb::{
    ConcurrencyMode, Database, MultimapTableDefinition, ReadableDatabase as _, ReadableTable,
    ReadableTableMetadata as _, TableDefinition,
};
use serde::{Deserialize, Serialize};

use super::{DiskIndexSeed, schema};
use crate::vfs::SourceStore;

mod executable;
mod generation;
pub mod inspection;
mod usage;
pub use executable::ExecutableCache;
pub use generation::DropGeneration;

const META: TableDefinition<&str, &[u8]> = TableDefinition::new("meta");
const SCHEMA: TableDefinition<&str, &[u8]> = TableDefinition::new("schema");
const FILES: TableDefinition<&str, &[u8]> = TableDefinition::new("files");
const BLOBS: TableDefinition<u128, &[u8]> = TableDefinition::new("blobs");
const NAMES: MultimapTableDefinition<&str, &str> = MultimapTableDefinition::new("names");
const CONTEXTS: TableDefinition<u128, &str> = TableDefinition::new("contexts");
const ARTIFACTS: TableDefinition<u128, &[u8]> = TableDefinition::new("artifacts");
const ARTIFACT_ORDER: TableDefinition<u128, u64> = TableDefinition::new("artifact_order");
const ARTIFACT_CLOCK: &str = "artifact_clock";
const PINNED_ARTIFACT: u64 = u64::MAX;
const MAX_TRANSIENT_ARTIFACTS: u64 = 256;
const MAX_TRANSIENT_ARTIFACT_BYTES: usize = 128 * 1024 * 1024;
const OWNER: &[u8] = b"tcl-lsp/rust/workspace-index";
const FORMAT_MAGIC: &[u8; 8] = b"TCLIDXDB";
/// Version of the redb tables and the file, blob, and artifact encodings.
pub const FORMAT_VERSION: u64 = 2;
const PRODUCER_MAGIC: [u8; 8] = *b"TCLIDXPR";
const PRODUCER_VERSION: u64 = 1;
const OWNERSHIP_MAGIC: [u8; 8] = *b"TCLIDXO1";
const RETIRED_MAGIC: [u8; 8] = *b"TCLIDXR1";
const MAX_BLOB: usize = 64 * 1024 * 1024;

type CacheError = Box<dyn std::error::Error + Send + Sync>;

/// Session-wide bounds used by the index writer and its idle maintenance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CacheLimits {
    /// Maximum reconstructable workspace and library rows retained in memory.
    pub max_pending_rows: usize,
    /// Build directories to retain, including the current build.
    pub max_builds: usize,
    /// Workspace databases to retain across kept builds.
    pub max_workspace_databases: usize,
    /// Workspace storage to retain, measured in MiB.
    pub max_workspace_mib: u64,
    /// Library databases to retain across kept builds.
    pub max_library_databases: usize,
    /// Library storage to retain, measured in MiB.
    pub max_library_mib: u64,
    /// Compiled artifact databases to retain across kept builds.
    pub max_artifact_databases: usize,
    /// Compiled artifact storage to retain, measured in MiB.
    pub max_artifact_mib: u64,
}

impl Default for CacheLimits {
    fn default() -> Self {
        Self {
            max_pending_rows: 16_384,
            max_builds: 3,
            max_workspace_databases: 64,
            max_workspace_mib: 512,
            max_library_databases: 32,
            max_library_mib: 256,
            max_artifact_databases: 256,
            max_artifact_mib: 256,
        }
    }
}

/// Hash raw input bytes for cache validation.
#[must_use]
pub fn digest(bytes: &[u8]) -> u128 {
    xxhash_rust::xxh3::xxh3_128(bytes)
}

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
    (bytes.len() <= MAX_BLOB).then(|| lz4_flex::compress_prepend_size(&bytes))
}

/// Restore the same index contribution with checked source positions.
#[must_use]
pub fn decode_diagnostic_seed(bytes: &[u8], uri: &str, len: usize) -> Option<DiskIndexSeed> {
    diagnostic_seed_facts(bytes)?.into_seed(uri, u32::try_from(len).ok()?)
}

fn diagnostic_seed_facts(bytes: &[u8]) -> Option<schema::SeedFacts> {
    let size = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    if size > MAX_BLOB {
        return None;
    }
    let bytes = lz4_flex::decompress_size_prepended(bytes).ok()?;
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

fn root_dir() -> PathBuf {
    std::env::var_os("TCL_LSP_INDEX_CACHE_DIR")
        .filter(|path| !path.is_empty())
        .map_or_else(|| tcl_userdirs::cache_dir().join("index"), PathBuf::from)
}

/// Add native cache provenance to the producing binary's build fields.
#[must_use]
pub fn producer_information(program: &str, build: &[(&str, &str)]) -> serde_json::Value {
    let mut fields: serde_json::Map<_, _> = build
        .iter()
        .map(|&(name, value)| {
            let value = (!value.is_empty()).then_some(value);
            (name.to_owned(), serde_json::json!(value))
        })
        .collect();
    fields.extend(
        [
            ("program", serde_json::json!(program)),
            (
                "executable",
                serde_json::json!(
                    std::env::current_exe()
                        .ok()
                        .map(|path| path.display().to_string())
                ),
            ),
            ("buildId", serde_json::json!(build_identity())),
            ("platform", platform_information()),
        ]
        .map(|(name, value)| (name.to_owned(), value)),
    );
    serde_json::Value::Object(fields)
}

/// Operating system and architecture for identifying the producing process.
#[must_use]
pub fn platform_information() -> serde_json::Value {
    serde_json::json!({
        "os": std::env::consts::OS,
        "osVersion": runtime_os_version(),
        "cpuArchitecture": std::env::consts::ARCH,
    })
}

fn runtime_os_version() -> Option<String> {
    if cfg!(target_os = "linux")
        && let Ok(release) = std::fs::read_to_string("/etc/os-release")
        && let Some(name) = release
            .lines()
            .find_map(|line| line.strip_prefix("PRETTY_NAME="))
    {
        return Some(name.trim_matches('"').to_owned());
    }
    let (program, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("/usr/bin/sw_vers", &["-productVersion"])
    } else if cfg!(target_os = "windows") {
        ("cmd.exe", &["/D", "/C", "ver"])
    } else {
        ("uname", &["-sr"])
    };
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .ok()?;
    let version = String::from_utf8_lossy(&output.stdout);
    let version = version.trim();
    (output.status.success() && !version.is_empty()).then(|| version.to_owned())
}

fn cache_filename(label: &str, key: u128) -> String {
    let label: String = label
        .chars()
        .take(64)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let label = label.trim_matches(['-', '.']);
    let label = if label.is_empty() { "index" } else { label };
    format!("{label}-{key:032x}.redb")
}

/// Emergency opt-out, evaluated independently of editor settings.
#[must_use]
pub fn disabled() -> bool {
    std::env::var_os("TCL_LSP_INDEX_CACHE_DISABLE").is_some_and(|v| !v.is_empty() && v != "0")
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

/// Identify the exact executable that reads and writes this cache family.
#[must_use]
pub fn build_identity() -> Option<&'static str> {
    static BUILD: OnceLock<Option<String>> = OnceLock::new();
    BUILD
        .get_or_init(|| {
            use std::io::Read as _;
            let mut exe = fs::File::open(std::env::current_exe().ok()?).ok()?;
            let mut hasher = xxhash_rust::xxh3::Xxh3::new();
            let mut buffer = vec![0; 256 * 1024];
            loop {
                let count = exe.read(&mut buffer).ok()?;
                if count == 0 {
                    break;
                }
                hasher.update(&buffer[..count]);
            }
            Some(format!(
                "{}-{:032x}",
                env!("CARGO_PKG_VERSION"),
                hasher.digest128()
            ))
        })
        .as_deref()
}

fn registry_for(path: &Path) -> Result<&'static [u8], CacheError> {
    if path.parent().and_then(Path::file_name) == Some(std::ffi::OsStr::new("artifacts")) {
        // VM and pack databases do not use the semantic facts schema.
        return Ok(br#"{"artifactOnly":1}"#);
    }
    registry()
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

fn builder() -> redb::Builder {
    let mut builder = Database::builder();
    builder.set_concurrency_mode(ConcurrencyMode::MultiWriter);
    builder.set_cache_size(16 * 1024 * 1024);
    builder
}

fn regular_file(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(io::Error::other("index path is not a regular file")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn receipt(path: &Path, tag: [u8; 8], identity: &[u8]) -> Vec<u8> {
    let mut bytes = tag.to_vec();
    let name = path.file_name().unwrap_or(path.as_os_str());
    bytes.extend_from_slice(&digest(name.as_encoded_bytes()).to_le_bytes());
    bytes.extend_from_slice(identity);
    bytes.extend_from_slice(&digest(&bytes).to_le_bytes());
    bytes
}

fn file_identity(metadata: &fs::Metadata) -> io::Result<Vec<u8>> {
    if !metadata.is_file() {
        return Err(io::Error::other("index path is not a regular file"));
    }
    let created = metadata
        .created()?
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?;
    let mut identity = created.as_nanos().to_le_bytes().to_vec();
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        identity.extend_from_slice(&metadata.dev().to_le_bytes());
        identity.extend_from_slice(&metadata.ino().to_le_bytes());
    }
    Ok(identity)
}

fn write_receipt(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_sidecar(path, bytes, true)
}

fn write_sidecar(path: &Path, bytes: &[u8], durable: bool) -> io::Result<()> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};
    static SERIAL: AtomicU64 = AtomicU64::new(0);

    if receipt_matches(path, bytes) {
        return Ok(());
    }
    let temp = path.with_extension(format!(
        "receipt-{}-{}",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        file.write_all(bytes)?;
        if durable {
            file.sync_all()?;
        }
        drop(file);
        fs::rename(&temp, path)?;
        #[cfg(unix)]
        if durable && let Some(parent) = path.parent() {
            fs::File::open(parent)?.sync_all()?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn receipt_matches(path: &Path, expected: &[u8]) -> bool {
    use std::io::Read as _;
    if !fs::symlink_metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.len() == expected.len() as u64)
    {
        return false;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| {
            file.take((expected.len() + 1) as u64)
                .read_to_end(&mut bytes)
        })
        .is_ok()
        && bytes == expected
}

fn mark_owned(path: &Path, before: Option<&[u8]>) {
    let Ok(identity) = fs::symlink_metadata(path).and_then(|meta| file_identity(&meta)) else {
        return;
    };
    if before.is_none_or(|before| before == identity) {
        let _ = write_receipt(
            &path.with_extension("owner"),
            &receipt(path, OWNERSHIP_MAGIC, &identity),
        );
    }
}

fn was_retired(path: &Path) -> bool {
    receipt_matches(
        &path.with_extension("retired"),
        &receipt(path, RETIRED_MAGIC, &[]),
    )
}

/// One successful or unsuccessful read made by an analysis.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Probe {
    path: String,
    hash: Option<[u8; 16]>,
}

impl Probe {
    /// A record of a read, including a miss.
    #[must_use]
    pub fn new(path: String, bytes: Option<&[u8]>) -> Self {
        Self {
            path,
            hash: bytes.map(|bytes| digest(bytes).to_le_bytes()),
        }
    }

    fn matches(&self, store: &dyn SourceStore) -> bool {
        self.hash
            == store
                .read(Path::new(&self.path))
                .ok()
                .as_deref()
                .map(|bytes| digest(bytes).to_le_bytes())
    }
}

#[derive(Serialize, Deserialize)]
struct FileRow {
    content: u128,
    context: u128,
    probes: Vec<Probe>,
    layout: schema::SeedLayout,
    names: Vec<String>,
}

impl FileRow {
    fn encode(&self) -> Result<Vec<u8>, CacheError> {
        let mut row = postcard::to_allocvec(self)?;
        let checksum = digest(&row).to_le_bytes();
        row.extend_from_slice(&checksum);
        Ok(row)
    }

    fn decode(bytes: &[u8]) -> Result<Self, CacheError> {
        let (row, checksum) = bytes
            .split_last_chunk::<16>()
            .ok_or("truncated index file row")?;
        if digest(row).to_le_bytes() != *checksum {
            return Err("index file row checksum mismatch".into());
        }
        Ok(postcard::from_bytes(row)?)
    }
}

/// An encoded file suitable for a background write transaction.
pub struct Entry {
    row: FileRow,
    compressed: BTreeMap<u128, Vec<u8>>,
}

impl Entry {
    /// Encode a disk-only seed. Oversized facts are analysed on each run.
    #[must_use]
    pub fn encode(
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
            let plain = postcard::to_allocvec(&facts).ok()?;
            if plain.len() > MAX_BLOB {
                return None;
            }
            let hash = digest(&plain);
            location.blob = Some(hash);
            compressed
                .entry(hash)
                .or_insert_with(|| lz4_flex::compress_prepend_size(&plain));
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
        Some(Self {
            row: FileRow {
                content: source_hash,
                context,
                probes,
                layout,
                names,
            },
            compressed,
        })
    }
}

/// A validated database handle and the drop epoch observed before analysis.
pub struct IndexCache {
    db: Database,
    epoch: std::sync::atomic::AtomicU64,
}

/// A cache reader that never creates, repairs, or writes a database.
pub struct IndexReader(redb::ReadOnlyDatabase, PathBuf);

impl IndexReader {
    /// Open an existing cache, following the same recovery names as writers.
    ///
    /// # Errors
    ///
    /// A missing, foreign, or unavailable cache can be treated as a cold miss.
    pub fn open(path: &Path) -> Result<Self, CacheError> {
        Self::open_inner(path, None)
    }

    /// Recover a previously owned cache if redb needs to replay an interrupted
    /// write. Clean caches still take the read-only path.
    ///
    /// # Errors
    ///
    /// A cache that still cannot be read is treated as a cold miss.
    pub fn open_after_crash(path: &Path, permission: &Arc<AtomicBool>) -> Result<Self, CacheError> {
        Self::open_inner(path, Some(permission))
    }

    fn open_inner(path: &Path, permission: Option<&Arc<AtomicBool>>) -> Result<Self, CacheError> {
        let mut candidate = path.to_path_buf();
        for _ in 0..8 {
            if !regular_file(&candidate)? {
                if was_retired(&candidate) {
                    candidate = recovery_path(path, &candidate);
                    continue;
                }
                return Err(io::Error::from(io::ErrorKind::NotFound).into());
            }
            let mut opened = builder().open_read_only(&candidate);
            if matches!(&opened, Err(redb::DatabaseError::RepairAborted))
                && let Some(permission) = permission
                && repair_interrupted_cache(&candidate, permission).is_ok()
            {
                opened = builder().open_read_only(&candidate);
            }
            match opened {
                Ok(db) => {
                    let fingerprint = digest(registry_for(&candidate)?).to_le_bytes();
                    let read = db.begin_read()?;
                    let meta = read.open_table(META)?;
                    if meta
                        .get("owner")?
                        .is_none_or(|value| value.value() != OWNER)
                        || meta
                            .get("schema")?
                            .is_none_or(|value| value.value() != fingerprint)
                        || read_format(&meta) != Some(FORMAT_VERSION)
                    {
                        return Err("unrecognised index cache".into());
                    }
                    drop(meta);
                    drop(read);
                    return Ok(Self(db, candidate));
                }
                Err(error) if recoverable_open_error(&error) => {
                    candidate = recovery_path(path, &candidate);
                }
                Err(error) => return Err(error.into()),
            }
        }
        Err("all index recovery files are damaged".into())
    }

    /// The latest epoch on disk, used to fence jobs queued before a clear.
    ///
    /// # Errors
    ///
    /// Returns an error when the header cannot be read.
    pub fn epoch(&self) -> Result<u64, CacheError> {
        let read = self.0.begin_read()?;
        Ok(read_epoch(&read.open_table(META)?))
    }

    /// Restore a file after validating its source and inputs.
    ///
    /// # Errors
    ///
    /// Returns the reason the row could not be reused.
    pub fn restore(
        &self,
        key: &str,
        uri: &str,
        source: &str,
        source_hash: u128,
        context: u128,
        store: &dyn SourceStore,
    ) -> Result<DiskIndexSeed, Miss> {
        restore_row(&self.0, key, uri, source, source_hash, context, store)
    }

    /// Fetch a checksum-validated compiled artifact.
    #[must_use]
    pub fn artifact(&self, key: u128) -> Option<Vec<u8>> {
        let read = self.0.begin_read().ok()?;
        let artifacts = read.open_table(ARTIFACTS).ok()?;
        let row = artifacts.get(key).ok()??;
        let payload = artifact_payload(key, row.value())?;
        Some(payload.to_vec())
    }

    /// Record a cache hit on filesystems that do not update access times.
    /// Called by an idle worker with a validated reader still open.
    ///
    /// # Errors
    ///
    /// The cache is gone or its metadata cannot be updated.
    pub fn record_use(&self) -> io::Result<()> {
        self.record_activity(true, 0)
    }

    /// Record idle-observed hits and an optional rebuild-cost estimate.
    ///
    /// # Errors
    ///
    /// The cache is gone or its metadata cannot be updated.
    pub fn record_activity(&self, hit: bool, rebuild_ms: u64) -> io::Result<()> {
        let file = fs::OpenOptions::new().write(true).open(&self.1)?;
        if hit {
            file.set_times(fs::FileTimes::new().set_accessed(std::time::SystemTime::now()))?;
        }
        usage::record(&self.1, &file.metadata()?, hit, rebuild_ms)
    }

    /// Path of the validated database, including a recovery suffix if present.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.1
    }
}

fn repair_interrupted_cache(path: &Path, permission: &Arc<AtomicBool>) -> Result<(), CacheError> {
    let identity = file_identity(&fs::symlink_metadata(path)?)?;
    if !permission.load(Ordering::Acquire)
        || !receipt_matches(
            &path.with_extension("owner"),
            &receipt(path, OWNERSHIP_MAGIC, &identity),
        )
    {
        return Err("interrupted index has no repair permission or verified owner".into());
    }
    let file = fs::OpenOptions::new().read(true).write(true).open(path)?;
    let metadata = file.metadata()?;
    if metadata.len() == 0 || file_identity(&metadata)? != identity {
        return Err("index was replaced before recovery".into());
    }
    let permission = Arc::clone(permission);
    let mut builder = builder();
    builder.set_repair_callback(move |session| {
        if !permission.load(Ordering::Acquire) {
            session.abort();
        }
    });
    let db = builder.create_with_backend(redb::backends::FileBackend::new(file))?;
    drop(db);
    Ok(())
}

/// Options for one bounded idle transaction.
#[derive(Default)]
pub struct IdleWrite<'a> {
    /// Keys still in the latest completed workspace inventory.
    pub inventory: Option<&'a std::collections::BTreeSet<String>>,
    /// Explicit row keys retired by watched-file events.
    pub removed: Option<&'a std::collections::BTreeSet<String>>,
    /// Clear the previous facts before accepting a new rebuild generation.
    pub replace: bool,
    /// Fingerprint and human-readable description of analysis inputs.
    pub context: Option<(u128, &'a str)>,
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

impl IndexCache {
    /// Cache path for the sorted, deduplicated set of workspace root URIs.
    #[must_use]
    pub fn workspace_path<'a>(roots: impl IntoIterator<Item = &'a str>) -> Option<PathBuf> {
        let mut roots: Vec<_> = roots.into_iter().collect();
        roots.sort_unstable();
        roots.dedup();
        if roots.is_empty() {
            return None;
        }
        let key = digest(&postcard::to_allocvec(&roots).ok()?);
        let label = roots[0]
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("workspace");
        Some(
            root_dir()
                .join(build_identity()?)
                .join("ws")
                .join(cache_filename(label, key)),
        )
    }

    /// Path to the per-library database for a canonical installation.
    #[must_use]
    pub fn library_path(root: &Path) -> Option<PathBuf> {
        let identity = digest(root.as_os_str().as_encoded_bytes());
        let label = root
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or("library");
        Some(
            root_dir()
                .join(build_identity()?)
                .join("lib")
                .join(cache_filename(label, identity)),
        )
    }

    /// Database for a versioned family of compiled artifacts.
    #[must_use]
    pub fn artifact_path(namespace: &str, version: u64, source: &Path) -> Option<PathBuf> {
        let key = digest(
            &postcard::to_allocvec(&(namespace, version, source.as_os_str().as_encoded_bytes()))
                .ok()?,
        );
        let label = source
            .file_stem()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or("source");
        Some(
            root_dir()
                .join(build_identity()?)
                .join("artifacts")
                .join(cache_filename(&format!("{namespace}-{label}"), key)),
        )
    }

    /// Open or initialise a database. The caller falls back to analysis on error.
    ///
    /// # Errors
    ///
    /// The database is inaccessible, corrupt, locked, or its schema cannot be built.
    pub fn open(path: &Path) -> Result<Self, CacheError> {
        Self::open_with_producer(path, None)
    }

    fn open_with_producer(
        path: &Path,
        producer: Option<&serde_json::Value>,
    ) -> Result<Self, CacheError> {
        let schema = registry_for(path)?;
        let exists = regular_file(path)?;
        let prior_identity = exists
            .then(|| {
                fs::symlink_metadata(path)
                    .and_then(|meta| file_identity(&meta))
                    .ok()
            })
            .flatten();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let db = if exists {
            builder().open(path)?
        } else {
            builder().create(path)?
        };
        let fingerprint = digest(schema).to_le_bytes();
        let ready = {
            let read = db.begin_read()?;
            read.open_table(META).ok().and_then(|meta| {
                let owner = meta.get("owner").ok()??;
                let actual = meta.get("schema").ok()??;
                (owner.value() == OWNER
                    && actual.value() == fingerprint
                    && read_format(&meta) == Some(FORMAT_VERSION)
                    && refreshed_producer(&meta, producer).is_none())
                .then(|| read_epoch(&meta))
            })
        };
        if let Some(epoch) = ready {
            mark_owned(path, prior_identity.as_deref());
            return Ok(Self {
                db,
                epoch: epoch.into(),
            });
        }
        let write = db.try_begin_write()?;
        let epoch = {
            let empty = write.list_tables()?.next().is_none()
                && write.list_multimap_tables()?.next().is_none();
            let mut meta = write.open_table(META)?;
            if meta
                .get("owner")?
                .map_or(!empty, |owner| owner.value() != OWNER)
            {
                return Err("foreign index database".into());
            }
            if read_format(&meta).is_some_and(|version| version > FORMAT_VERSION) {
                return Err("index format is newer than this executable".into());
            }
            let mut epoch = read_epoch(&meta);
            let reset = meta
                .get("schema")?
                .is_none_or(|value| value.value() != fingerprint)
                || read_format(&meta) != Some(FORMAT_VERSION);
            if reset {
                if !empty {
                    epoch = bump_epoch(&mut meta)?;
                }
                write.delete_table(FILES)?;
                write.delete_table(BLOBS)?;
                write.delete_multimap_table(NAMES)?;
                write.delete_table(CONTEXTS)?;
                write.delete_table(ARTIFACTS)?;
                write.delete_table(ARTIFACT_ORDER)?;
                meta.remove(ARTIFACT_CLOCK)?;
                write.open_table(SCHEMA)?.insert("registry", schema)?;
                meta.insert("owner", OWNER)?;
                meta.insert("schema", fingerprint.as_slice())?;
                let mut format = FORMAT_MAGIC.to_vec();
                format.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
                meta.insert("format", format.as_slice())?;
            }
            let updated = if reset {
                producer.cloned()
            } else {
                refreshed_producer(&meta, producer)
            };
            if let Some(producer) = updated {
                let mut record = PRODUCER_MAGIC.to_vec();
                record.extend_from_slice(&PRODUCER_VERSION.to_le_bytes());
                serde_json::to_writer(&mut record, &producer)?;
                record.extend_from_slice(&digest(&record).to_le_bytes());
                meta.insert("producer", record.as_slice())?;
            }
            epoch
        };
        write.commit()?;
        mark_owned(path, prior_identity.as_deref());
        Ok(Self {
            db,
            epoch: epoch.into(),
        })
    }

    /// Open the cache with an adjacent replacement for a damaged database.
    /// Damaged files with a matching ownership receipt can be retired after
    /// the replacement opens and an exclusive storage lock is available.
    ///
    /// # Errors
    ///
    /// Returns lock, permission, and I/O failures to the cold path.
    pub fn open_recovering(path: &Path) -> Result<(Self, Option<String>), CacheError> {
        Self::open_recovering_with_producer(path, None)
    }

    /// Open a recoverable cache and stamp new databases with their producer.
    ///
    /// # Errors
    ///
    /// Returns lock, permission, and I/O failures to the cold path.
    pub fn open_recovering_with_producer(
        path: &Path,
        producer: Option<&serde_json::Value>,
    ) -> Result<(Self, Option<String>), CacheError> {
        let mut candidate = path.to_path_buf();
        let mut recovery = None;
        let mut damaged: Vec<(PathBuf, fs::Metadata)> = Vec::new();
        for _ in 0..8 {
            if !regular_file(&candidate)? && was_retired(&candidate) {
                candidate = recovery_path(path, &candidate);
                continue;
            }
            match Self::open_with_producer(&candidate, producer) {
                Ok(db) => {
                    for (path, metadata) in damaged {
                        let _ = retire_damaged(&path, &metadata, &|| true);
                    }
                    return Ok((db, recovery));
                }
                Err(error) if recoverable_open_error(&*error) => {
                    if !index_upgrade_required(&*error)
                        && let Ok(metadata) = fs::symlink_metadata(&candidate)
                    {
                        damaged.push((candidate.clone(), metadata));
                    }
                    recovery = Some(format!("{}: {error}", candidate.display()));
                    candidate = recovery_path(path, &candidate);
                }
                Err(error) => return Err(error),
            }
        }
        Err("all index recovery files are damaged".into())
    }

    /// Read a file from one consistent database snapshot.
    ///
    /// # Errors
    ///
    /// A cache miss describes the failed validation. It never implies a
    /// document is absent from the workspace.
    pub fn restore(
        &self,
        key: &str,
        uri: &str,
        source: &str,
        source_hash: u128,
        context: u128,
        store: &dyn SourceStore,
    ) -> Result<DiskIndexSeed, Miss> {
        restore_row(&self.db, key, uri, source, source_hash, context, store)
    }

    /// The epoch observed by this writer handle.
    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.epoch.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Commit one compiled artifact while the write permission and epoch match.
    ///
    /// # Errors
    ///
    /// Returns storage errors or write contention to the idle writer.
    pub fn try_write_artifact(
        &self,
        key: u128,
        payload: &[u8],
        allowed: impl Fn() -> bool,
    ) -> Result<bool, CacheError> {
        self.write_artifact(key, payload, false, allowed)
    }

    /// Commit the small workspace-wide records used to bootstrap other reads.
    ///
    /// # Errors
    /// Returns storage errors or write contention to the idle writer.
    pub fn try_write_shared_artifact(
        &self,
        key: u128,
        payload: &[u8],
        allowed: impl Fn() -> bool,
    ) -> Result<bool, CacheError> {
        self.write_artifact(key, payload, true, allowed)
    }

    fn write_artifact(
        &self,
        key: u128,
        payload: &[u8],
        shared: bool,
        allowed: impl Fn() -> bool,
    ) -> Result<bool, CacheError> {
        if !allowed() {
            return Ok(false);
        }
        if payload.len() > MAX_BLOB {
            return Ok(true);
        }
        let txn = self.db.try_begin_write()?;
        {
            let mut meta = txn.open_table(META)?;
            if self.epoch() != read_epoch(&meta) {
                return Ok(false);
            }
            let mut artifacts = txn.open_table(ARTIFACTS)?;
            let mut order = txn.open_table(ARTIFACT_ORDER)?;
            let row = artifact_row(key, payload);
            artifacts.insert(key, row.as_slice())?;
            let position = if shared {
                PINNED_ARTIFACT
            } else {
                let clock = meta
                    .get(ARTIFACT_CLOCK)?
                    .and_then(|row| row.value().try_into().ok())
                    .map_or(0, u64::from_le_bytes);
                let next = clock
                    .checked_add(1)
                    .filter(|next| *next != PINNED_ARTIFACT)
                    .ok_or("index artifact clock exhausted")?;
                meta.insert(ARTIFACT_CLOCK, next.to_le_bytes().as_slice())?;
                next
            };
            order.insert(key, position)?;
            if !shared {
                trim_transient_artifacts(&mut artifacts, &mut order, key)?;
            }
        }
        if !allowed() {
            return Ok(false);
        }
        txn.commit()?;
        Ok(true)
    }

    /// The current epoch on disk, including clears by other processes.
    ///
    /// # Errors
    ///
    /// Returns an error when the database header cannot be read.
    pub fn latest_epoch(&self) -> Result<u64, CacheError> {
        let read = self.db.begin_read()?;
        Ok(read_epoch(&read.open_table(META)?))
    }

    /// Find saved library rows whose physical source files have gone away.
    /// Existing files outside the current loader's partial search survive.
    ///
    /// # Errors
    ///
    /// Returns storage errors or cancellation during an idle pass.
    pub fn missing_library_rows(
        &self,
        root: &Path,
        allowed: impl Fn() -> bool,
    ) -> Result<std::collections::BTreeSet<String>, CacheError> {
        use std::path::Component;

        let mut missing = std::collections::BTreeSet::new();
        if !fs::metadata(root).is_ok_and(|metadata| metadata.is_dir()) {
            return Ok(missing);
        }
        let read = self.db.begin_read()?;
        let files = match read.open_table(FILES) {
            Ok(files) => files,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(missing),
            Err(error) => return Err(error.into()),
        };
        for item in files.iter()? {
            if !allowed() {
                return Err("index maintenance yielded".into());
            }
            let (key, _) = item?;
            let relative = Path::new(key.value());
            if relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
                && fs::symlink_metadata(root.join(relative))
                    .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
            {
                missing.insert(key.value().to_owned());
            }
        }
        Ok(missing)
    }

    /// Try a small idle transaction without sleeping behind another writer.
    ///
    /// # Errors
    ///
    /// A busy database can be retried on a later idle turn.
    pub fn try_write_idle(
        &self,
        entries: &BTreeMap<String, std::sync::Arc<Entry>>,
        options: IdleWrite<'_>,
        allowed: impl Fn() -> bool,
    ) -> Result<bool, CacheError> {
        if !allowed() {
            return Ok(false);
        }
        self.commit_transaction(self.db.try_begin_write()?, entries, options, allowed)
    }

    /// Commit a batch without overwriting a concurrent drop or schema reset.
    /// When present, inventory contains every workspace file still eligible
    /// for restore, including currently open files whose old disk facts stay.
    ///
    /// # Errors
    ///
    /// Returns an I/O, storage, or encoding error if the batch cannot commit.
    pub fn write(
        &self,
        entries: &BTreeMap<String, Entry>,
        inventory: Option<&std::collections::BTreeSet<String>>,
    ) -> Result<(), CacheError> {
        self.write_scan(entries, inventory, false, None, || true)
            .map(|_| ())
    }

    /// Commit a workspace scan, optionally replacing the previous generation
    /// in the same transaction. Returns false if a drop or policy change won.
    ///
    /// # Errors
    ///
    /// Returns a storage or encoding error if the scan cannot commit.
    pub fn write_scan(
        &self,
        entries: &BTreeMap<String, Entry>,
        inventory: Option<&std::collections::BTreeSet<String>>,
        replace: bool,
        context: Option<(u128, &str)>,
        allowed: impl Fn() -> bool,
    ) -> Result<bool, CacheError> {
        let Some(txn) = ready_writer(&self.db, &allowed)? else {
            return Ok(false);
        };
        self.commit_transaction(
            txn,
            entries,
            IdleWrite {
                inventory,
                replace,
                context,
                removed: None,
            },
            allowed,
        )
    }

    fn commit_transaction<E: std::borrow::Borrow<Entry>>(
        &self,
        txn: redb::WriteTransaction,
        entries: &BTreeMap<String, E>,
        IdleWrite {
            inventory,
            removed,
            replace,
            context,
        }: IdleWrite<'_>,
        allowed: impl Fn() -> bool,
    ) -> Result<bool, CacheError> {
        let epoch = {
            let mut meta = txn.open_table(META)?;
            let fingerprint = digest(registry()?).to_le_bytes();
            let mut epoch = read_epoch(&meta);
            if !allowed()
                || epoch != self.epoch.load(std::sync::atomic::Ordering::Acquire)
                || meta
                    .get("schema")?
                    .is_none_or(|value| value.value() != fingerprint)
            {
                return Ok(false);
            }
            if replace {
                epoch = bump_epoch(&mut meta)?;
                delete_facts(&txn)?;
                txn.delete_table(CONTEXTS)?;
            }
            if let Some((key, description)) = context {
                txn.open_table(CONTEXTS)?.insert(key, description)?;
            }
            let mut files = txn.open_table(FILES)?;
            let mut blobs = txn.open_table(BLOBS)?;
            let mut names = txn.open_multimap_table(NAMES)?;
            let mut remove_names = |key: &str, payload: &[u8]| -> Result<(), CacheError> {
                // A corrupt row must not prevent replacement with valid facts.
                if let Ok(row) = FileRow::decode(payload) {
                    for name in row.names {
                        names.remove(name.as_str(), key)?;
                    }
                }
                Ok(())
            };
            if !replace && (inventory.is_some() || removed.is_some_and(|set| !set.is_empty())) {
                for item in files.extract_if(.., |key, _| {
                    inventory.is_some_and(|inventory| !inventory.contains(key))
                        || removed.is_some_and(|set| {
                            set.contains(key)
                                || key
                                    .strip_prefix("view:")
                                    .and_then(|view| view.split_once('\0'))
                                    .is_some_and(|(uri, _)| set.contains(uri))
                        })
                })? {
                    let (key, value) = item?;
                    remove_names(key.value(), value.value())?;
                }
            }
            for key in entries.keys() {
                if let Some(previous) = files.get(key.as_str())? {
                    remove_names(key, previous.value())?;
                }
            }
            for (key, entry) in entries {
                let entry = entry.borrow();
                for name in &entry.row.names {
                    names.insert(name.as_str(), key.as_str())?;
                }
                for (hash, compressed) in &entry.compressed {
                    if blobs
                        .get(*hash)?
                        .is_none_or(|old| old.value() != compressed.as_slice())
                    {
                        blobs.insert(*hash, compressed.as_slice())?;
                    }
                }
                let row = entry.row.encode()?;
                files.insert(key.as_str(), row.as_slice())?;
            }
            epoch
        };
        if !allowed() {
            return Ok(false);
        }
        txn.commit()?;
        self.epoch
            .fetch_max(epoch, std::sync::atomic::Ordering::Release);
        Ok(true)
    }
}

fn recovery_path(original: &Path, damaged: &Path) -> PathBuf {
    let key = digest(format!("index recovery {}", damaged.to_string_lossy()).as_bytes());
    let label = original
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
        .and_then(|name| name.rsplit_once('-').map(|(label, _)| label))
        .unwrap_or("index");
    original.with_file_name(cache_filename(&format!("{label}-recovered"), key))
}

fn restore_row(
    db: &impl redb::ReadableDatabase,
    key: &str,
    uri: &str,
    source: &str,
    source_hash: u128,
    context: u128,
    store: &dyn SourceStore,
) -> Result<DiskIndexSeed, Miss> {
    use redb::TableError::TableDoesNotExist;
    let read = db.begin_read().map_err(|_| Miss::Corrupt)?;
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
    if !row.probes.iter().all(|probe| probe.matches(store)) {
        return Err(Miss::ProbeChanged);
    }
    let blobs = read.open_table(BLOBS).map_err(|_| Miss::Corrupt)?;
    let facts = decode_seed(row.layout, &blobs).map_err(|_| Miss::Corrupt)?;
    let len = u32::try_from(source.len()).map_err(|_| Miss::Corrupt)?;
    facts.into_seed(uri, len).ok_or(Miss::Corrupt)
}

fn ready_writer(
    db: &Database,
    allowed: &impl Fn() -> bool,
) -> Result<Option<redb::WriteTransaction>, redb::TransactionError> {
    for _ in 0..5 {
        if !allowed() {
            return Ok(None);
        }
        match db.try_begin_write() {
            Ok(transaction) => return Ok(Some(transaction)),
            Err(redb::TransactionError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(error) => return Err(error),
        }
    }
    Err(redb::TransactionError::WouldBlock)
}

fn recoverable_open_error(error: &(dyn std::error::Error + 'static)) -> bool {
    match error.downcast_ref::<redb::DatabaseError>() {
        Some(redb::DatabaseError::Storage(redb::StorageError::Io(error))) => {
            matches!(
                error.kind(),
                io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
            )
        }
        Some(
            redb::DatabaseError::Storage(redb::StorageError::Corrupted(_))
            | redb::DatabaseError::RepairAborted
            | redb::DatabaseError::UpgradeRequired(_),
        ) => true,
        _ => false,
    }
}

fn index_upgrade_required(error: &(dyn std::error::Error + 'static)) -> bool {
    matches!(
        error.downcast_ref::<redb::DatabaseError>(),
        Some(redb::DatabaseError::UpgradeRequired(_))
    )
}

fn read_epoch(table: &impl ReadableTable<&'static str, &'static [u8]>) -> u64 {
    table
        .get("drop_epoch")
        .ok()
        .flatten()
        .and_then(|value| value.value().try_into().ok())
        .map_or(0, u64::from_le_bytes)
}

fn read_format(table: &impl ReadableTable<&'static str, &'static [u8]>) -> Option<u64> {
    let format = table.get("format").ok()??;
    let version = format.value().strip_prefix(FORMAT_MAGIC)?.try_into().ok()?;
    Some(u64::from_le_bytes(version))
}

fn is_digest(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Locate databases belonging to the cache layout, without following symlinks
/// or treating unrelated files in an overridden cache directory as indexes.
///
/// # Errors
///
/// Returns an error if the configured cache directory cannot be read.
pub fn databases() -> io::Result<Vec<PathBuf>> {
    let root = root_dir();
    let builds = match fs::read_dir(&root) {
        Ok(builds) => builds,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut databases = Vec::new();
    for build in builds.flatten() {
        if !build.file_type().is_ok_and(|ty| ty.is_dir()) {
            continue;
        }
        let name = build.file_name();
        if !name
            .to_str()
            .and_then(|name| name.rsplit_once('-'))
            .is_some_and(|(_, id)| is_digest(id))
        {
            continue;
        }
        for layer in ["ws", "lib", "artifacts"] {
            let dir = build.path().join(layer);
            if !fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
                continue;
            }
            for entry in fs::read_dir(dir)?.flatten() {
                let name = entry.file_name();
                if entry.file_type().is_ok_and(|ty| ty.is_file())
                    && name
                        .to_str()
                        .and_then(|name| name.strip_suffix(".redb"))
                        .is_some_and(|stem| {
                            is_digest(stem)
                                || stem.rsplit_once('-').is_some_and(|(_, key)| is_digest(key))
                        })
                {
                    databases.push(entry.path());
                }
            }
        }
    }
    databases.sort_by(|left, right| {
        let is_artifact = |path: &Path| {
            path.parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == "artifacts")
        };
        is_artifact(left)
            .cmp(&is_artifact(right))
            .then(left.cmp(right))
    });
    Ok(databases)
}

fn validate_owner(db: &impl redb::ReadableDatabase) -> Result<(), CacheError> {
    let txn = db.begin_read()?;
    let meta = txn.open_table(META)?;
    if meta
        .get("owner")?
        .is_none_or(|value| value.value() != OWNER)
    {
        return Err("foreign index database".into());
    }
    Ok(())
}

fn owned_reader(path: &Path) -> Result<redb::ReadOnlyDatabase, CacheError> {
    if !regular_file(path)? {
        return Err("index database no longer exists".into());
    }
    let db = builder().open_read_only(path)?;
    validate_owner(&db)?;
    Ok(db)
}

fn owned_database(path: &Path) -> Result<Database, CacheError> {
    if !regular_file(path)? {
        return Err("index database no longer exists".into());
    }
    let db = builder().open(path)?;
    validate_owner(&db)?;
    Ok(db)
}

fn drop_rows(db: &Database) -> Result<u64, CacheError> {
    let txn = ready_writer(db, &|| true)?.ok_or("index clear cancelled")?;
    let epoch = {
        let mut meta = txn.open_table(META)?;
        let epoch = bump_epoch(&mut meta)?;
        delete_facts(&txn)?;
        txn.delete_table(CONTEXTS)?;
        txn.delete_table(ARTIFACTS)?;
        txn.delete_table(ARTIFACT_ORDER)?;
        meta.remove(ARTIFACT_CLOCK)?;
        epoch
    };
    txn.commit()?;
    Ok(epoch)
}

fn bump_epoch(meta: &mut redb::Table<'_, &str, &[u8]>) -> Result<u64, CacheError> {
    let epoch = read_epoch(meta)
        .checked_add(1)
        .ok_or("index epoch exhausted")?;
    meta.insert("drop_epoch", epoch.to_le_bytes().as_slice())?;
    Ok(epoch)
}

fn delete_facts(txn: &redb::WriteTransaction) -> Result<(), CacheError> {
    txn.delete_table(FILES)?;
    txn.delete_table(BLOBS)?;
    txn.delete_multimap_table(NAMES)?;
    Ok(())
}

/// Clear an owned cache transactionally. Pending batches from before the
/// clear cannot refill it. Keeping the database file avoids unlinking a
/// database another server still has open.
///
/// # Errors
///
/// Returns an error for a foreign, corrupt, or inaccessible database.
pub fn drop_database(path: &Path) -> Result<(), CacheError> {
    let metadata = fs::symlink_metadata(path)?;
    if let Err(error) = owned_reader(path) {
        if recoverable_open_error(&*error) && !index_upgrade_required(&*error) {
            return retire_damaged(path, &metadata, &|| true);
        }
        return Err(error);
    }
    let db = owned_database(path)?;
    drop_rows(&db).map(|_| ())
}

/// The number of cleared databases and each database that failed to clear.
#[derive(Default)]
pub struct DropReport {
    /// Databases whose saved facts were cleared successfully.
    pub cleared: usize,
    /// Paths and errors for databases that could not be cleared.
    pub failures: Vec<(PathBuf, CacheError)>,
}

/// An exclusive clear of the cache and the generation it establishes.
pub struct SavedIndexClear {
    _fence: fs::File,
    generation: DropGeneration,
}

impl SavedIndexClear {
    /// Begin a clear before establishing post-clear writer targets.
    ///
    /// # Errors
    /// Returns an error if the clear cannot acquire or advance its fence.
    pub fn begin() -> io::Result<Self> {
        let (fence, generation) = generation::advance(&root_dir())?;
        Ok(Self {
            _fence: fence,
            generation,
        })
    }

    /// The generation freshly computed work can write against after the clear.
    #[must_use]
    pub fn generation(&self) -> DropGeneration {
        self.generation
    }

    /// Clear all owned databases while holding the cache-wide fence.
    ///
    /// # Errors
    /// Returns an error if the configured cache could not be enumerated.
    pub fn finish(self) -> io::Result<DropReport> {
        let Self { _fence, .. } = self;
        let mut report = DropReport::default();
        for path in databases()? {
            match drop_database(&path) {
                Ok(()) => report.cleared += 1,
                Err(error) => report.failures.push((path, error)),
            }
        }
        Ok(report)
    }
}

/// Clear every owned workspace and library index in the configured cache.
///
/// # Errors
///
/// Returns an error if the configured cache could not be enumerated. Errors
/// for individual databases are collected in the report.
pub fn drop_saved_indexes() -> io::Result<DropReport> {
    SavedIndexClear::begin()?.finish()
}

impl IndexCache {
    /// Invalidate this database after a verification mismatch.
    ///
    /// # Errors
    ///
    /// Returns a storage error if the clear cannot commit.
    pub fn invalidate(&self) -> Result<(), CacheError> {
        drop_rows(&self.db).map(|_| ())
    }
}

fn decode_blob(bytes: &[u8], expected: u128) -> Result<schema::ChunkFacts, CacheError> {
    let (size, block) = lz4_flex::block::uncompressed_size(bytes)?;
    if size > MAX_BLOB {
        return Err("oversized index blob".into());
    }
    let bytes = lz4_flex::block::decompress(block, size)?;
    if digest(&bytes) != expected {
        return Err("index blob checksum mismatch".into());
    }
    Ok(postcard::from_bytes(&bytes)?)
}

fn decode_seed(
    layout: schema::SeedLayout,
    blobs: &impl ReadableTable<u128, &'static [u8]>,
) -> Result<schema::SeedFacts, CacheError> {
    let mut chunks = Vec::new();
    for location in &layout.chunks {
        let facts = if let Some(hash) = location.blob {
            let value = blobs.get(hash)?.ok_or("missing index blob")?;
            decode_blob(value.value(), hash)?
        } else {
            schema::ChunkFacts::default()
        };
        chunks.push(facts);
    }
    schema::SeedFacts::from_chunks(layout, chunks).ok_or_else(|| "invalid chunk placement".into())
}

fn read_producer(
    meta: &impl ReadableTable<&'static str, &'static [u8]>,
) -> Result<Option<serde_json::Value>, CacheError> {
    let Some(producer) = meta.get("producer")? else {
        return Ok(None);
    };
    let (body, checksum) = producer
        .value()
        .split_last_chunk::<16>()
        .ok_or("truncated index producer record")?;
    let payload = body
        .strip_prefix(&PRODUCER_MAGIC)
        .and_then(|bytes| bytes.strip_prefix(&PRODUCER_VERSION.to_le_bytes()))
        .ok_or("unrecognised index producer record")?;
    if digest(body).to_le_bytes() != *checksum {
        return Err("index producer checksum does not match".into());
    }
    Ok(Some(serde_json::from_slice(payload)?))
}

fn refreshed_producer(
    meta: &impl ReadableTable<&'static str, &'static [u8]>,
    producer: Option<&serde_json::Value>,
) -> Option<serde_json::Value> {
    let producer = producer?;
    match read_producer(meta) {
        Ok(Some(mut recorded))
            if producer
                .get("source")
                .is_some_and(|source| recorded.get("source") != Some(source)) =>
        {
            recorded["source"] = producer["source"].clone();
            Some(recorded)
        }
        Err(_) => Some(producer.clone()),
        _ => None,
    }
}

fn artifact_row(key: u128, payload: &[u8]) -> Vec<u8> {
    let mut row = Vec::with_capacity(payload.len() + 16);
    row.extend_from_slice(payload);
    row.extend_from_slice(&artifact_checksum(key, payload).to_le_bytes());
    row
}

fn artifact_checksum(key: u128, payload: &[u8]) -> u128 {
    let mut hash = xxhash_rust::xxh3::Xxh3::new();
    hash.update(&key.to_le_bytes());
    hash.update(payload);
    hash.digest128()
}

fn trim_transient_artifacts(
    artifacts: &mut redb::Table<'_, u128, &'static [u8]>,
    order: &mut redb::Table<'_, u128, u64>,
    current: u128,
) -> Result<(), CacheError> {
    let mut count = 0;
    let mut bytes = 0_usize;
    let mut candidates = Vec::new();
    for row in order.iter()? {
        let (key, position) = row?;
        if position.value() == PINNED_ARTIFACT {
            continue;
        }
        let key = key.value();
        let Some(row) = artifacts.get(key)? else {
            continue;
        };
        let size = row.value().len();
        count += 1;
        bytes = bytes.saturating_add(size);
        if key != current {
            candidates.push((position.value(), key, size));
        }
    }
    if count <= MAX_TRANSIENT_ARTIFACTS && bytes <= MAX_TRANSIENT_ARTIFACT_BYTES {
        return Ok(());
    }
    candidates.sort_unstable_by_key(|(position, _, _)| *position);
    for (_, key, size) in candidates {
        artifacts.remove(key)?;
        order.remove(key)?;
        count -= 1;
        bytes -= size;
        if count <= MAX_TRANSIENT_ARTIFACTS && bytes <= MAX_TRANSIENT_ARTIFACT_BYTES {
            break;
        }
    }
    Ok(())
}

fn artifact_payload(key: u128, row: &[u8]) -> Option<&[u8]> {
    let (payload, checksum) = row.split_last_chunk::<16>()?;
    (payload.len() <= MAX_BLOB && artifact_checksum(key, payload).to_le_bytes() == *checksum)
        .then_some(payload)
}

/// Read producer provenance without decoding the database's indexed facts.
///
/// # Errors
///
/// Returns an error for a foreign database or an invalid provenance record.
pub fn inspect_producer(path: &Path) -> Result<serde_json::Value, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let meta = read.open_table(META)?;
    let producer = read_producer(&meta)?;
    Ok(serde_json::json!({
        "database": path.to_string_lossy(),
        "formatVersion": read_format(&meta),
        "provenanceVersion": producer.as_ref().map(|_| PRODUCER_VERSION),
        "producer": producer,
    }))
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

/// Remove unreachable blobs and compact an owned database when redb can do so.
///
/// # Errors
///
/// Returns an error if the database is foreign or the sweep fails.
pub fn compact_database(path: &Path) -> Result<(), CacheError> {
    let mut db = owned_database(path)?;
    let txn = db.begin_write()?;
    sweep_blobs(&txn, &|| true)?;
    txn.commit()?;
    // redb may refuse compaction while another process has the cache open.
    // The completed sweep is still useful and later writers reuse the pages.
    let _ = db.compact(redb::CompactionMode::Balanced);
    Ok(())
}

fn sweep_blobs(
    txn: &redb::WriteTransaction,
    allowed: &impl Fn() -> bool,
) -> Result<(), CacheError> {
    let files = txn.open_table(FILES)?;
    let mut blobs = txn.open_table(BLOBS)?;
    let mut live = std::collections::BTreeSet::new();
    for item in files.iter()? {
        if !allowed() {
            return Err("index maintenance yielded".into());
        }
        let (_, value) = item?;
        let row = FileRow::decode(value.value())?;
        live.extend(row.layout.chunks.into_iter().filter_map(|chunk| chunk.blob));
    }
    blobs.retain(|key, _| !allowed() || live.contains(&key))?;
    Ok(())
}

/// Keep the current build and apply the configured retention budgets.
/// Exclusively held, unverified, or concurrently edited databases are
/// skipped. The calling server can yield between candidates.
pub fn maintain_while_idle(current: &Path, limits: CacheLimits, allowed: impl Fn() -> bool) {
    let Ok(paths) = databases() else { return };
    maintain_paths(current, paths, limits, allowed);
}

fn maintain_paths(
    current: &Path,
    paths: Vec<PathBuf>,
    limits: CacheLimits,
    allowed: impl Fn() -> bool,
) {
    use std::collections::BTreeSet;
    use std::time::SystemTime;

    let live_path = IndexReader::open(current)
        .ok()
        .map(|reader| reader.path().to_path_buf());
    let build_for = |path: &Path| path.parent().and_then(Path::parent).map(Path::to_path_buf);
    let Some(current_build) = build_for(current) else {
        return;
    };
    let now = usage::timestamp(SystemTime::now());
    let mut builds = BTreeMap::<PathBuf, (u128, u64)>::new();
    let mut rows = Vec::new();
    for path in paths {
        if !allowed() {
            return;
        }
        let Some(build) = build_for(&path) else {
            continue;
        };
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        let owned = file_identity(&metadata).is_ok_and(|identity| {
            receipt_matches(
                &path.with_extension("owner"),
                &receipt(&path, OWNERSHIP_MAGIC, &identity),
            )
        });
        if !owned && owned_reader(&path).is_err() {
            continue;
        }
        let score = usage::eviction_score(&path, &metadata, now);
        let priority = (score.score, score.last_used_unix);
        builds
            .entry(build.clone())
            .and_modify(|best| *best = (*best).max(priority))
            .or_insert(priority);
        rows.push((priority, metadata.len(), path, build));
    }
    let mut builds: Vec<_> = builds.into_iter().collect();
    builds.sort_unstable_by_key(|(_, used)| std::cmp::Reverse(*used));
    let retained: BTreeSet<_> = std::iter::once(current_build.clone())
        .chain(
            builds
                .into_iter()
                .map(|(build, _)| build)
                .filter(|build| *build != current_build)
                .take(limits.max_builds.saturating_sub(1)),
        )
        .collect();
    let protected = live_path.as_deref().unwrap_or(current);
    rows.sort_unstable_by_key(|(priority, _, path, _)| {
        std::cmp::Reverse((path == protected, *priority))
    });
    let mut totals = BTreeMap::<_, (usize, u64)>::new();
    for (_, bytes, path, build) in rows {
        if !allowed() {
            return;
        }
        let layer = path
            .parent()
            .and_then(Path::file_name)
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or_default();
        let quota = match layer {
            "ws" => Some((limits.max_workspace_databases, limits.max_workspace_mib)),
            "lib" => Some((limits.max_library_databases, limits.max_library_mib)),
            "artifacts" => Some((limits.max_artifact_databases, limits.max_artifact_mib)),
            _ => None,
        };
        let counts = totals.entry(layer.to_owned()).or_default();
        let over_limit = quota.is_some_and(|(count, mib)| {
            counts.0 >= count || counts.1.saturating_add(bytes) > mib.saturating_mul(1024 * 1024)
        });
        if protected != path
            && (!retained.contains(&build) || over_limit)
            && evict_owned_if_closed(&path, &allowed).is_ok()
        {
            if let Some(parent) = path.parent() {
                let _ = fs::remove_dir(parent);
            }
            let _ = fs::remove_dir(&build);
            continue;
        }
        counts.0 += 1;
        counts.1 = counts.1.saturating_add(bytes);
    }
}

fn evict_owned_if_closed(path: &Path, allowed: &impl Fn() -> bool) -> Result<(), CacheError> {
    // A readable owner marker is required before requesting exclusivity,
    // since an exclusive open can otherwise attempt repair.
    let metadata = fs::symlink_metadata(path)?;
    if let Err(error) = owned_reader(path) {
        if recoverable_open_error(&*error) && !index_upgrade_required(&*error) {
            return retire_damaged(path, &metadata, allowed);
        }
        return Err(error);
    }
    let db = redb::Builder::new().open(path)?;
    validate_owner(&db)?;
    let current = fs::symlink_metadata(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if (metadata.dev(), metadata.ino()) != (current.dev(), current.ino()) {
            return Err("cache was replaced during maintenance".into());
        }
    }
    // Taking the redb writer lock updates the modification time itself.
    #[cfg(not(unix))]
    if metadata.created()? != current.created()? {
        return Err("cache was replaced during maintenance".into());
    }
    if !metadata.is_file() || !current.is_file() || !allowed() {
        return Err("index path is not a regular file".into());
    }
    let _ = fs::remove_file(path.with_extension("owner"));
    let _ = fs::remove_file(path.with_extension("usage"));
    let result = fs::remove_file(path);
    drop(db);
    Ok(result?)
}

fn retire_damaged(
    path: &Path,
    metadata: &fs::Metadata,
    allowed: &impl Fn() -> bool,
) -> Result<(), CacheError> {
    use redb::StorageBackend as _;
    use std::ops::Bound::Unbounded;

    let identity = file_identity(metadata)?;
    let owner = path.with_extension("owner");
    if !receipt_matches(&owner, &receipt(path, OWNERSHIP_MAGIC, &identity)) {
        return Err("damaged index has no matching ownership receipt".into());
    }
    let file = fs::OpenOptions::new().read(true).write(true).open(path)?;
    if file_identity(&file.metadata()?)? != identity {
        return Err("cache was replaced during maintenance".into());
    }
    let backend = redb::backends::FileBackend::new(file);
    if !backend.try_lock_range(Unbounded, Unbounded)? {
        return Err("damaged index is in use".into());
    }
    let current = fs::symlink_metadata(path)?;
    if file_identity(&current)? != identity
        || current.modified()? != metadata.modified()?
        || current.len() != metadata.len()
        || !allowed()
    {
        return Err("cache changed during maintenance".into());
    }
    // Keep an on-disk redirect so the same recovery generation remains
    // discoverable after unlinking the damaged member of the chain.
    write_receipt(
        &path.with_extension("retired"),
        &receipt(path, RETIRED_MAGIC, &[]),
    )?;
    if !allowed() {
        return Err("index maintenance yielded".into());
    }
    fs::remove_file(path)?;
    drop(backend);
    let _ = fs::remove_file(owner);
    let _ = fs::remove_file(path.with_extension("usage"));
    Ok(())
}

/// Sweep orphaned payloads when an idle writer has a sufficiently large
/// database. Future writes can reuse the freed pages.
pub fn sweep_while_idle(path: &Path, allowed: impl Fn() -> bool) {
    const SWEEP_AFTER_BYTES: u64 = 16 * 1024 * 1024;
    let Ok(reader) = IndexReader::open(path) else {
        return;
    };
    let path = reader.path().to_path_buf();
    drop(reader);
    let path = path.as_path();
    let Ok(file) = fs::metadata(path) else { return };
    if !allowed() || file.len() < SWEEP_AFTER_BYTES {
        return;
    }
    let Ok(mut db) = owned_database(path) else {
        return;
    };
    let Ok(txn) = db.try_begin_write() else {
        return;
    };
    if sweep_blobs(&txn, &allowed).is_err() || !allowed() {
        return;
    }
    let compact = txn.stats().is_ok_and(|stats| {
        let written = stats
            .stored_bytes()
            .saturating_add(stats.metadata_bytes())
            .saturating_add(stats.fragmented_bytes());
        file.len().saturating_sub(written) > SWEEP_AFTER_BYTES && written < file.len() / 2
    });
    if txn.commit().is_ok() && compact && allowed() {
        // redb refuses compaction when another process has the database open.
        let _ = db.compact(redb::CompactionMode::Balanced);
    }
}

/// Summarise a saved index without decoding file or artifact rows.
///
/// # Errors
/// Returns an error for a foreign database or unreadable metadata.
pub fn summarize(path: &Path) -> Result<serde_json::Value, CacheError> {
    let db = owned_reader(path)?;
    let read = db.begin_read()?;
    let meta = read.open_table(META)?;
    let files = match read.open_table(FILES) {
        Ok(table) => table.len()?,
        Err(redb::TableError::TableDoesNotExist(_)) => 0,
        Err(error) => return Err(error.into()),
    };
    let artifacts = match read.open_table(ARTIFACTS) {
        Ok(table) => table.len()?,
        Err(redb::TableError::TableDoesNotExist(_)) => 0,
        Err(error) => return Err(error.into()),
    };
    let producer = read_producer(&meta)?;
    Ok(serde_json::json!({
        "database": path.to_string_lossy(),
        "files": files,
        "artifacts": artifacts,
        "layer": path.parent().and_then(Path::file_name).map(|name| name.to_string_lossy()),
        "formatVersion": read_format(&meta),
        "dropEpoch": read_epoch(&meta),
        "usage": usage::inspect(path),
        "bytes": fs::metadata(path)?.len(),
        "build": path.parent().and_then(Path::parent).and_then(Path::file_name).map(|name| name.to_string_lossy()),
        "producer": producer,
        "schema": meta.get("schema")?.and_then(|row| {
            let bytes: [u8; 16] = row.value().try_into().ok()?;
            Some(format!("{:032x}", u128::from_le_bytes(bytes)))
        }),
    }))
}

/// Summarise saved indexes without restoring or changing their rows.
#[must_use]
pub fn status() -> serde_json::Value {
    let root = root_dir();
    let paths = match databases() {
        Ok(paths) => paths,
        Err(error) => {
            return serde_json::json!({"root": root.to_string_lossy(), "error": error.to_string()});
        }
    };
    let indexes = paths
        .iter()
        .map(|path| {
            summarize(path).unwrap_or_else(|error| {
        serde_json::json!({"database": path.to_string_lossy(), "error": error.to_string()})
    })
        })
        .collect::<Vec<_>>();
    serde_json::json!({"root": root.to_string_lossy(), "disabled": disabled(), "databases": indexes})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vfs::NativeStore;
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
    fn producer_provenance_survives_drop_and_detects_changes() {
        let temp = TemporaryDirectory::new();
        let path = temp.0.join("test.redb");
        let producer =
            serde_json::json!({"gitCommit": "abc", "platform": {"cpuArchitecture": "aarch64"}});
        let (cache, _) = IndexCache::open_recovering_with_producer(&path, Some(&producer)).unwrap();
        drop_rows(&cache.db).unwrap();
        assert_eq!(inspect_producer(&path).unwrap()["producer"], producer);

        let txn = cache.db.begin_write().unwrap();
        {
            let mut meta = txn.open_table(META).unwrap();
            let mut record = meta.get("producer").unwrap().unwrap().value().to_vec();
            record[16] ^= 1;
            meta.insert("producer", record.as_slice()).unwrap();
        }
        txn.commit().unwrap();
        assert!(IndexReader::open(&path).is_ok());
        assert!(
            inspect_producer(&path)
                .unwrap_err()
                .to_string()
                .contains("checksum")
        );
        assert!(inspect(&path, true).is_err());
    }

    #[test]
    fn artifact_keys_and_drop_epochs_are_validated() {
        let temp = TemporaryDirectory::new();
        let path = temp.0.join("artifacts.redb");
        let cache = IndexCache::open(&path).unwrap();
        assert!(cache.try_write_artifact(1, b"saved", || true).unwrap());
        let reader = IndexReader::open(&path).unwrap();
        assert_eq!(reader.artifact(1).as_deref(), Some(b"saved".as_slice()));

        let txn = cache.db.begin_write().unwrap();
        {
            let mut rows = txn.open_table(ARTIFACTS).unwrap();
            let written = rows.get(1).unwrap().unwrap().value().to_vec();
            rows.insert(2, written.as_slice()).unwrap();
        }
        txn.commit().unwrap();
        assert!(reader.artifact(2).is_none());
        assert!(inspect(&path, true).is_err());
        assert!(cache.try_write_artifact(2, b"repaired", || true).unwrap());
        assert!(inspect(&path, true).is_ok());

        drop_database(&path).unwrap();
        assert!(reader.artifact(1).is_none());
        assert!(!cache.try_write_artifact(1, b"stale", || true).unwrap());
        let new = IndexCache::open(&path).unwrap();
        assert!(new.try_write_artifact(1, b"current", || true).unwrap());
        assert_eq!(reader.artifact(1).as_deref(), Some(b"current".as_slice()));
    }

    #[test]
    fn artifact_retention_keeps_shared_and_recent_records() {
        let temp = TemporaryDirectory::new();
        let path = temp.0.join("artifacts.redb");
        let cache = IndexCache::open(&path).unwrap();
        assert!(
            cache
                .try_write_shared_artifact(0, b"discovery", || true)
                .unwrap()
        );
        let oldest = u128::from(MAX_TRANSIENT_ARTIFACTS) + 2;
        for key in (2..=oldest).rev() {
            assert!(cache.try_write_artifact(key, b"tab", || true).unwrap());
        }
        assert!(cache.try_write_artifact(1, b"new tab", || true).unwrap());
        let reader = IndexReader::open(&path).unwrap();
        assert_eq!(reader.artifact(0).as_deref(), Some(b"discovery".as_slice()));
        assert_eq!(reader.artifact(1).as_deref(), Some(b"new tab".as_slice()));
        assert!(reader.artifact(oldest).is_none());
        assert!(reader.artifact(oldest - 1).is_none());
        assert!(reader.artifact(oldest - 2).is_some());
    }

    #[test]
    fn idle_eviction_removes_only_closed_owned_databases() {
        let temp = TemporaryDirectory::new();
        let path = temp.0.join("owned.redb");
        let cache = IndexCache::open(&path).unwrap();
        assert!(evict_owned_if_closed(&path, &|| true).is_err());
        assert!(path.is_file());
        drop(cache);
        evict_owned_if_closed(&path, &|| true).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn a_validated_read_can_record_recency_explicitly() {
        let temp = TemporaryDirectory::new();
        let path = temp.0.join("recent.redb");
        drop(IndexCache::open(&path).unwrap());
        let reader = IndexReader::open(&path).unwrap();
        let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
        let stale = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(10_000);
        file.set_times(fs::FileTimes::new().set_accessed(stale))
            .unwrap();
        reader.record_use().unwrap();
        assert!(file.metadata().unwrap().accessed().unwrap() > stale);
    }

    #[test]
    fn idle_eviction_keeps_expensive_reusable_rows_under_the_library_limit() {
        let temp = TemporaryDirectory::new();
        let build = temp.0.join("build");
        let current = build.join("ws/project.redb");
        let costly = build.join("lib/costly.redb");
        let cheap = build.join("lib/cheap.redb");
        for path in [&current, &costly, &cheap] {
            drop(IndexCache::open(path).unwrap());
        }
        IndexReader::open(&costly)
            .unwrap()
            .record_activity(true, 4000)
            .unwrap();
        IndexReader::open(&cheap)
            .unwrap()
            .record_activity(true, 10)
            .unwrap();
        maintain_paths(
            &current,
            vec![current.clone(), costly.clone(), cheap.clone()],
            CacheLimits {
                max_library_databases: 1,
                ..CacheLimits::default()
            },
            || true,
        );
        assert!(costly.is_file());
        assert!(!cheap.exists());
        assert!(current.is_file());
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
        let txn = db.db.begin_write().unwrap();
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
