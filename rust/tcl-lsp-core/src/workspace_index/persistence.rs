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
use std::sync::OnceLock;

use redb::{
    ConcurrencyMode, Database, MultimapTableDefinition, ReadableDatabase as _, ReadableTable,
    ReadableTableMetadata as _, TableDefinition,
};
use serde::{Deserialize, Serialize};

use super::{DiskIndexSeed, schema};
use crate::vfs::SourceStore;

const META: TableDefinition<&str, &[u8]> = TableDefinition::new("meta");
const SCHEMA: TableDefinition<&str, &[u8]> = TableDefinition::new("schema");
const FILES: TableDefinition<&str, &[u8]> = TableDefinition::new("files");
const BLOBS: TableDefinition<u128, &[u8]> = TableDefinition::new("blobs");
const NAMES: MultimapTableDefinition<&str, &str> = MultimapTableDefinition::new("names");
const CONTEXTS: TableDefinition<u128, &str> = TableDefinition::new("contexts");
const ARTIFACTS: TableDefinition<u128, &[u8]> = TableDefinition::new("artifacts");
const OWNER: &[u8] = b"tcl-lsp/rust/workspace-index";
const FORMAT_MAGIC: &[u8; 8] = b"TCLIDXDB";
/// Version of the redb tables and the file, blob, and artifact encodings.
pub const FORMAT_VERSION: u64 = 1;
const PRODUCER_MAGIC: [u8; 8] = *b"TCLIDXPR";
const PRODUCER_VERSION: u64 = 1;
const MAX_BLOB: usize = 64 * 1024 * 1024;

type CacheError = Box<dyn std::error::Error + Send + Sync>;

/// Session-wide bounds used by the index writer and its idle maintenance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CacheLimits {
    /// Maximum queued workspace and library rows.
    pub max_pending_rows: usize,
    /// Build directories to retain, including the current build.
    pub max_builds: usize,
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

fn root_dir() -> PathBuf {
    std::env::var_os("TCL_LSP_INDEX_CACHE_DIR")
        .filter(|path| !path.is_empty())
        .map_or_else(|| tcl_userdirs::cache_dir().join("index"), PathBuf::from)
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
pub struct IndexReader(redb::ReadOnlyDatabase);

impl IndexReader {
    /// Open an existing cache, following the same recovery names as writers.
    ///
    /// # Errors
    ///
    /// A missing, foreign, or unavailable cache can be treated as a cold miss.
    pub fn open(path: &Path) -> Result<Self, CacheError> {
        let mut candidate = path.to_path_buf();
        for _ in 0..8 {
            if !regular_file(&candidate)? {
                return Err(io::Error::from(io::ErrorKind::NotFound).into());
            }
            match builder().open_read_only(&candidate) {
                Ok(db) => {
                    let fingerprint = digest(registry()?).to_le_bytes();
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
                    return Ok(Self(db));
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
        let schema = registry()?;
        let exists = regular_file(path)?;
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
        Ok(Self {
            db,
            epoch: epoch.into(),
        })
    }

    /// Open the cache with an adjacent replacement for a damaged database.
    /// The damaged file is left in place because a running server may still
    /// hold its file handle.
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
        for _ in 0..8 {
            match Self::open_with_producer(&candidate, producer) {
                Ok(db) => return Ok((db, recovery)),
                Err(error) if recoverable_open_error(&*error) => {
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
        if !allowed() {
            return Ok(false);
        }
        if payload.len() > MAX_BLOB {
            return Ok(true);
        }
        let txn = self.db.try_begin_write()?;
        {
            let meta = txn.open_table(META)?;
            if self.epoch() != read_epoch(&meta) {
                return Ok(false);
            }
            let mut artifacts = txn.open_table(ARTIFACTS)?;
            let row = artifact_row(key, payload);
            artifacts.insert(key, row.as_slice())?;
            if artifacts.len()? > 256 {
                let victim = artifacts.iter()?.find_map(|row| {
                    row.ok()
                        .map(|(key, _)| key.value())
                        .filter(|row| *row != key)
                });
                if let Some(victim) = victim {
                    artifacts.remove(victim)?;
                }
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

/// Clear every owned workspace and library index in the configured cache.
///
/// # Errors
///
/// Returns an error if the configured cache could not be enumerated. Errors
/// for individual databases are collected in the report.
pub fn drop_saved_indexes() -> io::Result<DropReport> {
    let mut report = DropReport::default();
    for path in databases()? {
        match drop_database(&path) {
            Ok(()) => report.cleared += 1,
            Err(error) => report.failures.push((path, error)),
        }
    }
    Ok(report)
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
    if let Ok(table) = read.open_table(ARTIFACTS) {
        for entry in table.iter()? {
            let (key, row) = entry?;
            if with_facts && artifact_payload(key.value(), row.value()).is_none() {
                return Err("invalid index artifact checksum".into());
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
    use std::collections::BTreeSet;
    use std::time::SystemTime;

    let Ok(paths) = databases() else { return };
    let build_for = |path: &Path| path.parent().and_then(Path::parent).map(Path::to_path_buf);
    let Some(current_build) = build_for(current) else {
        return;
    };
    let mut builds = BTreeMap::<PathBuf, SystemTime>::new();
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
        let used = metadata
            .modified()
            .unwrap_or(SystemTime::UNIX_EPOCH)
            .max(metadata.accessed().unwrap_or(SystemTime::UNIX_EPOCH));
        builds
            .entry(build.clone())
            .and_modify(|time| *time = (*time).max(used))
            .or_insert(used);
        rows.push((used, metadata.len(), path, build));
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
    rows.sort_unstable_by_key(|(used, _, _, _)| std::cmp::Reverse(*used));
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
            "lib" => Some((limits.max_library_databases, limits.max_library_mib)),
            "artifacts" => Some((limits.max_artifact_databases, limits.max_artifact_mib)),
            _ => None,
        };
        let counts = totals.entry(layer.to_owned()).or_default();
        let over_limit = quota.is_some_and(|(count, mib)| {
            counts.0 >= count || counts.1.saturating_add(bytes) > mib.saturating_mul(1024 * 1024)
        });
        if path != current
            && (!retained.contains(&build) || over_limit)
            && evict_owned_if_closed(&path).is_ok()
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

fn evict_owned_if_closed(path: &Path) -> Result<(), CacheError> {
    // A readable owner marker is required before requesting exclusivity,
    // since an exclusive open can otherwise attempt repair.
    drop(owned_reader(path)?);
    let metadata = fs::symlink_metadata(path)?;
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
    if !metadata.is_file() || !current.is_file() {
        return Err("index path is not a regular file".into());
    }
    let result = fs::remove_file(path);
    drop(db);
    Ok(result?)
}

/// Sweep orphaned payloads when an idle writer has a sufficiently large
/// database. Future writes can reuse the freed pages.
pub fn sweep_while_idle(path: &Path, allowed: impl Fn() -> bool) {
    const SWEEP_AFTER_BYTES: u64 = 16 * 1024 * 1024;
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
    let details = |path: &Path| -> Result<serde_json::Value, CacheError> {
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
        Ok(serde_json::json!({
            "database": path.to_string_lossy(),
            "files": files,
            "artifacts": artifacts,
            "layer": path.parent().and_then(Path::file_name).map(|name| name.to_string_lossy()),
            "formatVersion": read_format(&meta),
            "bytes": fs::metadata(path)?.len(),
            "build": path.parent().and_then(Path::parent).and_then(Path::file_name).map(|name| name.to_string_lossy()),
            "schema": meta.get("schema")?.and_then(|row| {
                let bytes: [u8; 16] = row.value().try_into().ok()?;
                Some(format!("{:032x}", u128::from_le_bytes(bytes)))
            }),
        }))
    };
    let indexes = paths
        .iter()
        .map(|path| {
            details(path).unwrap_or_else(|error| {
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

    struct TemporaryDirectory(PathBuf);

    impl TemporaryDirectory {
        fn new() -> Self {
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
    fn idle_eviction_removes_only_closed_owned_databases() {
        let temp = TemporaryDirectory::new();
        let path = temp.0.join("owned.redb");
        let cache = IndexCache::open(&path).unwrap();
        assert!(evict_owned_if_closed(&path).is_err());
        assert!(path.is_file());
        drop(cache);
        evict_owned_if_closed(&path).unwrap();
        assert!(!path.exists());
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
        let first = fs::read_dir(&temp.0)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|candidate| *candidate != path)
            .unwrap();
        fs::write(&first, b"broken replacement").unwrap();
        let (next, recovery) = IndexCache::open_recovering(&path).unwrap();
        assert!(recovery.is_some());
        drop(next);
        assert_eq!(fs::read(&path).unwrap(), b"broken primary");
        assert_eq!(fs::read(&first).unwrap(), b"broken replacement");
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 3);
    }
}
