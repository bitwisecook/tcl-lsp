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

use std::collections::{BTreeMap, BTreeSet, btree_map::Entry as MapEntry};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use tcl_lsp_core::workspace_index::{
    DiskIndexSeed,
    persistence::{self, ExecutableCache, IndexCache, IndexReader, RestoreIndex},
};
use tcl_spectcl::cache::{ExecutableArtifactStore, ExecutableSources};

use crate::vfs::{DirEntry, Metadata, SourceStore};

pub(super) mod discovery;
mod evidence;
mod prebuild;
pub(super) mod probes;
pub(super) mod published_diagnostics;
mod writer;
pub use prebuild::build_library_indexes;
pub(super) use writer::Fact;
pub use writer::IndexActivity;

/// Keys for the saved diagnostic report and open-tab facts for a file URI.
#[must_use]
pub fn document_artifact_keys(uri: &str) -> [u128; 2] {
    published_diagnostics::document_artifact_keys(uri)
}

/// Recheck saved directory, file, and path probes without loading packages.
///
/// # Errors
/// Returns the decoding error if the saved probe format cannot be read.
pub fn validate_index_probes(
    bytes: &[u8],
    store: &dyn SourceStore,
) -> Result<bool, serde_json::Error> {
    Ok(serde_json::from_slice::<probes::Dependencies>(bytes)?.matches(store))
}

pub(super) struct PackCache {
    permission: Arc<std::sync::atomic::AtomicBool>,
    rebuild: bool,
    executable_sources: ExecutableSources,
}

pub(super) struct PackCacheResult {
    jobs: Vec<writer::Job>,
    restored: usize,
    queued: usize,
    pub(super) executable_sources: ExecutableSources,
}

struct PackExecutableCache {
    cache: ExecutableCache,
    source_digest: u128,
    writer: writer::Writer,
    target: Arc<writer::Target>,
    runtime: tokio::runtime::Handle,
    client: crate::Client,
    rebuild: bool,
}

impl ExecutableArtifactStore for PackExecutableCache {
    fn enabled(&self) -> bool {
        self.target.enabled()
    }

    fn restore(&self, key: u128) -> Option<Vec<u8>> {
        if self.rebuild || !self.target.enabled() {
            return None;
        }
        let payload = self.cache.restore(key)?;
        let current = persistence::DropGeneration::capture_for(self.target.path()).ok()?;
        if self.target.generation() != Some(current) || !self.target.enabled() {
            return None;
        }
        let mut job = writer::Job::new(Arc::clone(&self.target));
        job.used = true;
        let _runtime = self.runtime.enter();
        self.writer.enqueue(job, &self.client);
        Some(payload)
    }

    fn queue(
        &self,
        key: u128,
        rebuild_ms: u64,
        encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>,
    ) {
        if !self.target.enabled() {
            return;
        }
        let cache = self.cache.clone();
        let source_digest = self.source_digest;
        let mut job = writer::Job::new(Arc::clone(&self.target));
        job.rebuild_ms = rebuild_ms;
        job.insert_artifact(
            cache.row_key(key),
            writer::PendingArtifact::Deferred(Box::new(move || {
                cache.seal(key, source_digest, encode()?)
            })),
        );
        let _runtime = self.runtime.enter();
        self.writer.enqueue(job, &self.client);
    }
}

fn spectcl_database(path: &Path) -> Option<PathBuf> {
    use tcl_spectcl::cache::{EVALUATED_FORMAT_VERSION, EVALUATED_NAMESPACE};
    path.to_str()?;
    let canonical = std::fs::canonicalize(path).ok();
    IndexCache::artifact_path(
        EVALUATED_NAMESPACE,
        EVALUATED_FORMAT_VERSION,
        canonical.as_deref().unwrap_or(path),
    )
}

pub(super) fn load_cached_packs(
    cache: Option<PackCache>,
    load: impl FnOnce() -> tcl_spectcl::PackSet,
) -> (tcl_spectcl::PackSet, Option<PackCacheResult>) {
    use tcl_spectcl::cache::{EVALUATED_FORMAT_VERSION, EVALUATED_NAMESPACE};
    let Some(cache) = cache else {
        return (load(), None);
    };
    let (packs, report) =
        tcl_spectcl::cache::with_executable_sources(Arc::clone(&cache.executable_sources), || {
            tcl_spectcl::cache::with_evaluated_cache(spectcl_database, cache.rebuild, load)
        });
    let queued = report.pending.len();
    let mut jobs: Vec<_> = report
        .pending
        .into_iter()
        .map(|artifact| {
            let target = writer::Target::new_at_generation(
                artifact.database,
                Arc::clone(&cache.permission),
                artifact.epoch,
                Some(artifact.generation),
            )
            .with_source(CacheSource::Artifact {
                namespace: EVALUATED_NAMESPACE,
                version: EVALUATED_FORMAT_VERSION,
                file: artifact.source,
                merged_inputs: Vec::new(),
                name: artifact.pack_name,
                vocabulary: artifact.vocabulary_version,
            });
            let mut job = writer::Job::new(Arc::new(target));
            job.rebuild_ms = artifact.rebuild_ms;
            let record = artifact.record;
            job.insert_artifact(
                record.row_key(),
                writer::PendingArtifact::Deferred(Box::new(move || record.seal())),
            );
            job
        })
        .collect();
    jobs.extend(report.used.into_iter().map(|path| {
        let target = writer::Target::new(path, Arc::clone(&cache.permission), None);
        let mut job = writer::Job::new(Arc::new(target));
        job.used = true;
        job
    }));
    (
        packs,
        Some(PackCacheResult {
            jobs,
            restored: report.restored,
            queued,
            executable_sources: cache.executable_sources,
        }),
    )
}

impl crate::Backend {
    pub(super) fn apply_cache_limits(&self, cfg: &serde_json::Value, revision: Option<u64>) {
        if revision.is_some_and(|revision| {
            revision
                != self
                    .index_config_revision
                    .load(std::sync::atomic::Ordering::Acquire)
        }) {
            return;
        }
        let mut limits = serde_json::Map::new();
        if let Some(configured) = cfg
            .pointer("/workspaceScan/cacheLimits")
            .and_then(serde_json::Value::as_object)
        {
            limits.extend(
                configured
                    .iter()
                    .filter(|(_, value)| {
                        value
                            .as_u64()
                            .is_some_and(|number| number > 0 && usize::try_from(number).is_ok())
                    })
                    .map(|(key, value)| (key.clone(), value.clone())),
            );
        }
        let limits = serde_json::from_value(serde_json::Value::Object(limits)).unwrap_or_default();
        self.workspace_cache_refresh.writer.set_limits(limits);
    }

    pub(super) fn cache_limits(&self) -> persistence::CacheLimits {
        self.workspace_cache_refresh.writer.limits()
    }

    pub(super) async fn pack_cache(&self, rebuild: bool) -> Option<PackCache> {
        let permission = self.index_write_permission().await?;
        let generation = persistence::DropGeneration::capture().ok()?;
        let write_permission = Arc::clone(&permission);
        let writer = self.workspace_cache_refresh.writer.clone();
        let client = self.client.clone();
        let runtime = tokio::runtime::Handle::try_current().ok()?;
        let executable_sources: ExecutableSources = Arc::new(move |source| {
            use tcl_spectcl::cache::{EVALUATED_FORMAT_VERSION, EVALUATED_NAMESPACE};
            if !write_permission.load(std::sync::atomic::Ordering::Acquire) {
                return None;
            }
            source.path.to_str()?;
            let inputs: Vec<_> = source
                .merged_inputs
                .iter()
                .map(|(path, _)| Some(PathBuf::from(path.to_str()?)))
                .collect::<Option<_>>()?;
            let (path, namespace, version) = if inputs.is_empty() {
                (
                    spectcl_database(source.path)?,
                    EVALUATED_NAMESPACE,
                    EVALUATED_FORMAT_VERSION,
                )
            } else {
                let namespace = "spectcl.hooks";
                let version = 1;
                let layout = tcl_spectcl::cache::merged_source_digest(
                    inputs.iter().map(|path| (path.as_path(), 0)),
                );
                let stem = source.path.file_stem()?.to_str()?;
                let identity = source
                    .path
                    .with_file_name(format!("{stem}-{layout:032x}.tclspec"));
                (
                    IndexCache::artifact_path(namespace, version, &identity)?,
                    namespace,
                    version,
                )
            };
            let epoch = IndexReader::open(&path)
                .ok()
                .and_then(|reader| reader.epoch().ok());
            let cache = ExecutableCache::new(path.clone(), source.scope.as_bytes());
            let target = writer::Target::new_at_generation(
                path,
                Arc::clone(&write_permission),
                epoch,
                Some(generation),
            )
            .with_source(CacheSource::Artifact {
                namespace,
                version,
                file: source.path.to_path_buf(),
                merged_inputs: inputs,
                name: source.name.to_owned(),
                vocabulary: source.vocabulary.to_owned(),
            });
            Some(Arc::new(PackExecutableCache {
                cache,
                source_digest: source.source_digest,
                writer: writer.clone(),
                target: Arc::new(target),
                runtime: runtime.clone(),
                client: client.clone(),
                rebuild,
            }))
        });
        Some(PackCache {
            permission,
            rebuild,
            executable_sources,
        })
    }

    pub(super) async fn publish_pack_cache(&self, result: Option<PackCacheResult>) {
        let Some(PackCacheResult {
            jobs,
            restored,
            queued,
            ..
        }) = result
        else {
            return;
        };
        self.workspace_cache_refresh
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .spec_tcl = Some((restored, queued));
        for job in jobs {
            self.workspace_cache_refresh
                .writer
                .enqueue(job, &self.client);
        }
        self.client
            .log_message(
                crate::MessageType::LOG,
                format!("index: SpecTcl restored={restored}, queued={queued}"),
            )
            .await;
    }
}

fn index_producer() -> &'static serde_json::Value {
    static PRODUCER: OnceLock<serde_json::Value> = OnceLock::new();
    PRODUCER.get_or_init(|| {
        persistence::producer_information("tcl-lsp-server", &tcl_version::BUILD_FIELDS)
    })
}

#[derive(Clone)]
pub(super) enum CacheSource {
    Workspace(Vec<String>),
    Library(PathBuf),
    Artifact {
        namespace: &'static str,
        version: u64,
        file: PathBuf,
        merged_inputs: Vec<PathBuf>,
        name: String,
        vocabulary: String,
    },
}

impl CacheSource {
    fn producer(&self) -> serde_json::Value {
        let mut producer = index_producer().clone();
        producer["source"] = match self {
            Self::Workspace(roots) => serde_json::json!({"kind": "workspace", "roots": roots}),
            Self::Library(root) => {
                let mut resolver = crate::PackageResolver::new();
                resolver.scan_tree_in(&crate::vfs::NativeStore, root, 1);
                let packages: BTreeSet<_> = resolver
                    .registrations()
                    .map(|info| {
                        (
                            &info.name,
                            &info.version,
                            info.pkg_index_path.to_string_lossy(),
                        )
                    })
                    .collect();
                let packages: Vec<_> = packages.into_iter().map(|(name, version, declared_by)| {
                    serde_json::json!({"name": name, "version": version, "declaredBy": declared_by})
                }).collect();
                serde_json::json!({"kind": "library", "directory": root.to_string_lossy(), "packages": packages})
            }
            Self::Artifact {
                namespace,
                version,
                file,
                merged_inputs,
                name,
                vocabulary,
            } => {
                let mut value = serde_json::json!({
                    "kind": "artifact", "namespace": namespace, "formatVersion": version,
                    "file": file.to_string_lossy(), "name": name, "specTclVersion": vocabulary,
                });
                if !merged_inputs.is_empty() {
                    value["files"] = serde_json::json!(merged_inputs);
                }
                value
            }
        };
        producer
    }
}

type ProbeValue = Arc<std::sync::OnceLock<Result<Arc<[u8]>, io::ErrorKind>>>;

/// Share sidecar reads and misses among the files of one disk scan.
#[derive(Debug)]
pub(super) struct ScanProbes(Arc<dyn SourceStore>, Mutex<BTreeMap<PathBuf, ProbeValue>>);

impl ScanProbes {
    pub(super) fn new(store: Arc<dyn SourceStore>) -> Self {
        Self(store, Mutex::default())
    }
}

fn is_stub_sidecar(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".tcl.stubs"))
}

impl SourceStore for ScanProbes {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        if !is_stub_sidecar(path) {
            return self.0.read(path);
        }
        let slot = Arc::clone(
            self.1
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .entry(path.to_path_buf())
                .or_default(),
        );
        slot.get_or_init(|| {
            self.0
                .read(path)
                .map(Arc::from)
                .map_err(|error| error.kind())
        })
        .as_ref()
        .map(|bytes| bytes.to_vec())
        .map_err(|kind| io::Error::from(*kind))
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        String::from_utf8(self.read(path)?)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    fn source_encoding(&self) -> Option<tcl_dialect::DeclaredEncoding> {
        self.0.source_encoding()
    }

    fn read_source(
        &self,
        path: &Path,
    ) -> io::Result<(String, tcl_lsp_core::source_decode::DecodeReport)> {
        if is_stub_sidecar(path) {
            return Ok(self.decode_source(&self.read(path)?));
        }
        self.0.read_source(path)
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        self.0.read_dir(path)
    }

    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.0.metadata(path)
    }

    fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        self.0.write(path, contents)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.0.create_dir_all(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonicalize(path)
    }
}

pub(super) struct ScanCache {
    reader: Mutex<Option<Arc<IndexReader>>>,
    pub(super) item_trees: Arc<Mutex<persistence::ItemTreeSnapshots>>,
    target: Arc<writer::Target>,
    pub(super) context: u128,
    context_description: String,
    analysis: crate::ScanAnalysisInputs,
    report: Arc<Mutex<serde_json::Value>>,
    read_status: &'static str,
    pub(super) startup: Mutex<Option<ScanWrite>>,
    startup_generation: Option<persistence::DropGeneration>,
    rebuild: bool,
    roots: Vec<String>,
    diagnostics_overlay: Option<u64>,
}

pub(super) fn fingerprint(value: &impl serde::Serialize) -> u128 {
    persistence::digest(&serde_json::to_vec(value).expect("serialisable index inputs"))
}

fn elapsed_ms(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_millis())
        .unwrap_or(u64::MAX)
        .max(1)
}

async fn open_workspace(
    roots: Vec<String>,
    inputs: serde_json::Value,
    analysis: crate::ScanAnalysisInputs,
    permission: Arc<std::sync::atomic::AtomicBool>,
    rebuild: bool,
    diagnostics_overlay: Option<u64>,
) -> Option<Arc<ScanCache>> {
    crate::rt::spawn_blocking(move || {
        if !permission.load(std::sync::atomic::Ordering::Acquire) {
            return None;
        }
        let path = IndexCache::workspace_path(roots.iter().map(String::as_str))?;
        let startup_generation = Some(persistence::DropGeneration::capture_for(&path).ok()?);
        let opened = IndexReader::open_after_crash(&path, &permission);
        let read_status = match &opened {
            Ok(reader) if reader.path() == path => "opened",
            Ok(_) => "recoveryFile",
            Err(error)
                if error
                    .downcast_ref::<io::Error>()
                    .is_some_and(|error| error.kind() == io::ErrorKind::NotFound) =>
            {
                "missing"
            }
            Err(_) => "unavailable",
        };
        let reader = opened.ok();
        let epoch = reader.as_ref().and_then(|db| db.epoch().ok());
        let item_trees = (!rebuild)
            .then(|| reader.as_ref()?.artifact(persistence::ITEM_TREES))
            .flatten()
            .map_or_else(persistence::ItemTreeSnapshots::default, |bytes| {
                persistence::ItemTreeSnapshots::from_artifact(&bytes)
            });
        Some(Arc::new(ScanCache {
            target: Arc::new(
                writer::Target::new_at_generation(path, permission, epoch, startup_generation)
                    .with_source(CacheSource::Workspace(roots.clone())),
            ),
            reader: Mutex::new(if rebuild { None } else { reader.map(Arc::new) }),
            item_trees: Arc::new(Mutex::new(item_trees)),
            context: fingerprint(&(&inputs["packKey"], &inputs["packFingerprint"])),
            context_description: inputs.to_string(),
            analysis,
            report: Arc::default(),
            read_status,
            startup: Mutex::new(Some(ScanWrite::default())),
            startup_generation,
            rebuild,
            roots,
            diagnostics_overlay,
        }))
    })
    .await
    .ok()
    .flatten()
}

#[derive(Default)]
pub(super) struct ScanWrite {
    entries: BTreeMap<String, (Fact, Option<writer::Replay>)>,
    pub(super) restored: usize,
    pub(super) analysed: usize,
    pub(super) misses: BTreeMap<persistence::Miss, usize>,
    pub(super) inventory: BTreeSet<String>,
    pub(super) views_restored: usize,
    pub(super) views_analysed: usize,
    discovery: Option<discovery::Snapshot>,
    discovery_restored: bool,
}

impl ScanWrite {
    pub(super) fn record_file(&mut self, key: String, fact: Fact) {
        self.entries.insert(key, (fact, None));
    }

    pub(super) fn merge_entries(&mut self, other: &mut Self) {
        self.entries.append(&mut other.entries);
    }
}

pub(super) struct ScanReport {
    pub(super) stats: ScanWrite,
    pub(super) destination: Arc<Mutex<serde_json::Value>>,
    pub(super) saved: usize,
}

impl ScanReport {
    fn record_scan(&self, cache: &ScanCache, elapsed: std::time::Duration) {
        let write = &self.stats;
        *self
            .destination
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = serde_json::json!({
            "restored": write.restored, "analysed": write.analysed,
            "viewsRestored": write.views_restored, "viewsAnalysed": write.views_analysed,
            "saved": null,
            "elapsedMs": elapsed_ms(elapsed),
            "rebuild": cache.rebuild,
            "readStatus": cache.read_status,
            "packageDiscoveryRestored": write.discovery_restored,
            "misses": write.misses.iter().map(|(reason, count)| (format!("{reason:?}"), count))
                .collect::<BTreeMap<_, _>>(),
        });
    }

    fn finish(self) -> String {
        let write = self.stats;
        let saved = self.saved;
        self.destination
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)["saved"] = serde_json::json!(saved);
        format!(
            "index: workspace restored={}, analysed={} (views restored={}, analysed={}, saved={saved}, misses={:?})",
            write.restored,
            write.analysed,
            write.views_restored,
            write.views_analysed,
            write.misses,
        )
    }
}

impl ScanCache {
    pub(super) fn database_path(&self) -> &Path {
        self.target.path()
    }

    pub(super) fn scan_report(&self) -> serde_json::Value {
        self.report
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

#[derive(Default)]
pub(super) struct WorkspaceCacheRefresh {
    writer: writer::Writer,
    pending: Mutex<BTreeSet<PathBuf>>,
    session: Mutex<SessionIndexActivity>,
}

#[derive(Default)]
struct SessionIndexActivity {
    spec_tcl: Option<(usize, usize)>,
    library_restored: usize,
    library_analysed: usize,
}

impl WorkspaceCacheRefresh {
    pub(super) fn queue<'a>(&self, uris: impl IntoIterator<Item = &'a crate::Uri>) {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(
                uris.into_iter()
                    .filter_map(|uri| uri.to_file_path().map(std::borrow::Cow::into_owned))
                    .filter(|path| crate::is_tcl_source(path)),
            );
    }

    fn flush_paths(&self) -> BTreeSet<PathBuf> {
        std::mem::take(
            &mut *self
                .pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }
}

fn workspace_replay(
    cache: &Arc<ScanCache>,
    store: Arc<dyn SourceStore>,
    overrides: Arc<std::collections::HashMap<String, String>>,
) -> writer::Replay {
    let inputs = crate::WorkspaceScanInputs {
        files: Vec::new(),
        open: std::collections::HashSet::new(),
        analysis: cache.analysis.clone(),
        cache: Some(Arc::clone(cache)),
    };
    Arc::new(move |key| {
        let uri = key.parse::<crate::Uri>().ok()?;
        let path = uri.to_file_path()?;
        match crate::Backend::scan_workspace_file(&path, &inputs, &overrides, store.as_ref()) {
            Some(file) => file.fact.map(|fact| writer::Pending::Ready(fact, None)),
            None => Some(writer::Pending::Remove),
        }
    })
}

pub(super) struct ViewRefresh {
    path: PathBuf,
    store: Arc<dyn SourceStore>,
    text: Arc<str>,
    seed: Arc<DiskIndexSeed>,
    context: u128,
}

pub(super) type ViewAnalyser = Arc<dyn Fn(&str, &str) -> DiskIndexSeed + Send + Sync>;

fn view_replay(
    path: PathBuf,
    store: Arc<dyn SourceStore>,
    text: &str,
    namespace: String,
    context: u128,
    analyse: ViewAnalyser,
) -> writer::Replay {
    let expected = persistence::digest(text.as_bytes());
    Arc::new(move |_| {
        let bytes = store.read(&path).ok()?;
        let (raw, _) = store.decode_source(&bytes);
        let text = tcl_lexer::normalise_lone_cr(&raw);
        if persistence::digest(text.as_bytes()) != expected {
            return None;
        }
        let fact = Fact {
            seed: Arc::new(analyse(&text, &namespace)),
            text: Arc::from(text.as_ref()),
            source_hash: persistence::digest(&bytes),
            context,
            probes: Some(Vec::new()),
        };
        Some(writer::Pending::Ready(fact, None))
    })
}

impl ViewRefresh {
    fn read(&self) -> Option<Fact> {
        let source_hash = matching_disk_hash(self.store.as_ref(), &self.path, &self.text)?;
        Some(Fact {
            seed: Arc::clone(&self.seed),
            text: Arc::clone(&self.text),
            source_hash,
            context: self.context,
            probes: Some(Vec::new()),
        })
    }
}

fn matching_disk_hash(store: &dyn SourceStore, path: &Path, text: &str) -> Option<u128> {
    let bytes = store.read(path).ok()?;
    let (decoded, _) = store.decode_source(&bytes);
    (tcl_lexer::normalise_lone_cr(&decoded) == text).then(|| persistence::digest(&bytes))
}

/// Identify the package directory that owns this implementation file. A
/// module may put its version in its filename and omit both index scripts.
fn library_root(store: &dyn SourceStore, file: &Path) -> Option<PathBuf> {
    let parent = file.parent()?;
    for dir in parent
        .ancestors()
        .take(8)
        .filter(|dir| dir.parent().is_some())
    {
        if store.is_file(&dir.join("pkgIndex.tcl"))
            || store.is_file(&dir.join("tclIndex"))
            || store.is_file(&dir.join("tclindex"))
            || store.is_file(&dir.join("init.tcl"))
            || store.is_file(&dir.join("tclpkg.tcl"))
        {
            return Some(dir.to_path_buf());
        }
    }
    file.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("tm"))
        .then(|| parent.to_path_buf())
}

struct LibraryInputs {
    pub(super) folders: Vec<crate::Uri>,
    pub(super) open: std::collections::HashSet<crate::Uri>,
    pub(super) analysis: crate::ScanAnalysisInputs,
    pub(super) overrides: Arc<std::collections::HashMap<String, String>>,
    permission: Option<Arc<std::sync::atomic::AtomicBool>>,
}

struct LibraryBatch {
    files: Vec<crate::LibraryIndexFile>,
    unchanged: crate::LibraryChecks,
    fallback: Vec<PathBuf>,
    databases: BTreeMap<PathBuf, LibraryCache>,
    restored: usize,
}

struct LibraryCache {
    reader: Option<IndexReader>,
    job: writer::Job,
    replay: writer::Replay,
}

/// Use the physical installation as the cache family. Per-file validation
/// handles releases and edits without hashing the entire library on a request.
fn open_library(
    store: &Arc<dyn SourceStore>,
    root: &Path,
    analysis: &crate::ScanAnalysisInputs,
    overrides: &Arc<std::collections::HashMap<String, String>>,
    permission: Arc<std::sync::atomic::AtomicBool>,
) -> Option<LibraryCache> {
    let db_path = library_cache_path(store.as_ref(), root)?;
    let generation = persistence::DropGeneration::capture_for(&db_path).ok()?;
    let reader = IndexReader::open(&db_path).ok();
    let epoch = reader.as_ref().and_then(|db| db.epoch().ok());
    let target = writer::Target::new_at_generation(db_path, permission, epoch, Some(generation))
        .with_source(CacheSource::Library(root.to_path_buf()));
    let root = root.to_path_buf();
    let analysis = analysis.clone();
    let overrides = Arc::clone(overrides);
    let store = Arc::clone(store);
    let replay = Arc::new(move |relative: &str| {
        let path = root.join(relative);
        let uri = crate::canonical_file_uri(&path)?;
        let bytes = match store.read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Some(writer::Pending::Remove);
            }
            Err(_) => return None,
        };
        let (raw, _) = store.decode_source(&bytes);
        let text = tcl_lexer::normalise_lone_cr(&raw);
        let dialect = crate::Backend::dialect_for_closed_sync(
            &uri,
            &text,
            overrides.get(uri.as_str()).map(String::as_str),
            &analysis.folder_dialects,
            &analysis.default_dialect,
        );
        let source = LibrarySource {
            path: &path,
            uri,
            text: &text,
            dialect: &dialect,
            source_hash: persistence::digest(&bytes),
        };
        let fact = source.fact(store.as_ref(), &analysis, source.context(&analysis));
        Some(writer::Pending::Ready(fact, None))
    });
    Some(LibraryCache {
        reader,
        job: writer::Job::new(Arc::new(target)),
        replay,
    })
}

fn library_cache_path(store: &dyn SourceStore, root: &Path) -> Option<PathBuf> {
    let path = store
        .canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf());
    IndexCache::library_path(&path)
}

struct LibrarySource<'a> {
    path: &'a Path,
    uri: crate::Uri,
    text: &'a str,
    dialect: &'a str,
    source_hash: u128,
}

impl LibrarySource<'_> {
    fn context(&self, inputs: &crate::ScanAnalysisInputs) -> u128 {
        fingerprint(&(inputs.pack_key, self.dialect, &inputs.resource))
    }

    fn analyse(
        &self,
        inputs: &crate::ScanAnalysisInputs,
        read: impl FnMut(&Path) -> io::Result<String>,
    ) -> DiskIndexSeed {
        let analysis = inputs
            .resource
            .clone()
            .apply(tcl_compiler::analyser::Analyser::new())
            .with_pack_overlay(inputs.pack_key)
            .analyse_for_workspace_index_in(self.text, self.dialect, self.path, read);
        DiskIndexSeed::from_analysis(self.uri.as_str(), analysis)
    }

    fn restore_or_analyse(
        &self,
        store: &dyn SourceStore,
        inputs: &crate::ScanAnalysisInputs,
        cache: &mut LibraryCache,
        relative: &str,
    ) -> (Arc<DiskIndexSeed>, bool) {
        let context = self.context(inputs);
        if let Some(seed) = cache.reader.as_ref().and_then(|db| {
            db.restore(
                relative,
                self.uri.as_str(),
                self.text,
                self.source_hash,
                context,
                store,
            )
            .ok()
        }) {
            cache.job.used = true;
            return (Arc::new(seed), true);
        }
        let started = std::time::Instant::now();
        let fact = self.fact(store, inputs, context);
        cache.job.rebuild_ms = cache
            .job
            .rebuild_ms
            .saturating_add(elapsed_ms(started.elapsed()));
        let seed = Arc::clone(&fact.seed);
        cache.job.rows.insert(
            relative.to_owned(),
            writer::Pending::Ready(fact, Some(Arc::clone(&cache.replay))),
        );
        (seed, false)
    }

    fn fact(
        &self,
        store: &dyn SourceStore,
        inputs: &crate::ScanAnalysisInputs,
        context: u128,
    ) -> Fact {
        let recording = probes::ProbeStore::bytes_only(store);
        Fact {
            seed: Arc::new(self.analyse(inputs, |path| recording.read_to_string(path))),
            text: Arc::from(self.text),
            source_hash: self.source_hash,
            context,
            probes: recording.into_file_probes(),
        }
    }
}

fn scan_libraries(
    store: &Arc<dyn SourceStore>,
    replay_store: &Arc<dyn SourceStore>,
    paths: Vec<PathBuf>,
    inputs: &LibraryInputs,
    expected: &std::collections::HashMap<crate::Uri, crate::LibrarySnapshot>,
) -> LibraryBatch {
    let mut batch = LibraryBatch {
        files: Vec::new(),
        unchanged: crate::LibraryChecks::new(),
        fallback: Vec::new(),
        databases: BTreeMap::new(),
        restored: 0,
    };
    for path in paths {
        let Some(uri) = crate::canonical_file_uri(&path) else {
            continue;
        };
        if inputs.open.contains(&uri)
            || inputs
                .folders
                .iter()
                .any(|root| crate::uri_under_folder(uri.as_str(), root.as_str()))
        {
            batch.fallback.push(path);
            continue;
        }
        let stamp = crate::library_file_stamp(&uri);
        let saved = expected.get(&uri);
        if stamp.is_some() && saved.is_some_and(|snapshot| snapshot.stamp == stamp) {
            batch.unchanged.insert(uri, stamp);
            continue;
        }
        let Some(root) = library_root(store.as_ref(), &path) else {
            batch.fallback.push(path);
            continue;
        };
        let Ok(bytes) = store.read(&path) else {
            continue;
        };
        let (raw, _) = store.decode_source(&bytes);
        let text = tcl_lexer::normalise_lone_cr(&raw);
        if saved.is_some_and(|saved| *saved.text == *text) {
            let stamp = stamp.filter(|stamp| Some(*stamp) == crate::library_file_stamp(&uri));
            batch.unchanged.insert(uri, stamp);
            continue;
        }
        let dialect = crate::Backend::dialect_for_closed_sync(
            &uri,
            &text,
            inputs.overrides.get(uri.as_str()).map(String::as_str),
            &inputs.analysis.folder_dialects,
            &inputs.analysis.default_dialect,
        );
        let source = LibrarySource {
            path: &path,
            uri,
            text: &text,
            dialect: &dialect,
            source_hash: persistence::digest(&bytes),
        };
        let relative = path
            .strip_prefix(&root)
            .ok()
            .and_then(Path::to_str)
            .map(str::to_owned);
        let cache = inputs.permission.as_ref().and_then(|permission| {
            if !permission.load(std::sync::atomic::Ordering::Acquire) {
                return None;
            }
            match batch.databases.entry(root) {
                MapEntry::Occupied(slot) => Some(slot.into_mut()),
                MapEntry::Vacant(slot) => {
                    let cache = open_library(
                        replay_store,
                        slot.key(),
                        &inputs.analysis,
                        &inputs.overrides,
                        Arc::clone(permission),
                    )?;
                    Some(slot.insert(cache))
                }
            }
        });
        let (seed, restored) = match (cache, relative) {
            (Some(cache), Some(relative)) => {
                source.restore_or_analyse(store.as_ref(), &inputs.analysis, cache, &relative)
            }
            _ => (
                Arc::new(source.analyse(&inputs.analysis, |path| store.read_to_string(path))),
                false,
            ),
        };
        let stamp = stamp.filter(|stamp| Some(*stamp) == crate::library_file_stamp(&source.uri));
        batch.restored += usize::from(restored);
        batch.files.push(crate::LibraryIndexFile {
            uri: source.uri,
            text: Arc::from(text.as_ref()),
            seed,
            dialect,
            line_index: Arc::new(tcl_lexer::LineIndex::new_lsp(&text)),
            stamp,
        });
    }
    batch
}

impl ScanCache {
    pub(super) fn discover(
        &self,
        store: &dyn SourceStore,
        roots: &[PathBuf],
        paths: &[PathBuf],
        max_files: usize,
        fresh: impl FnOnce(&dyn SourceStore) -> (crate::PackageResolver, Vec<PathBuf>),
    ) -> (crate::PackageResolver, Vec<PathBuf>) {
        let Ok(context) = serde_json::to_vec(&(roots, paths, max_files)) else {
            return fresh(store);
        };
        let context = persistence::digest(&context);
        let reader = self
            .reader
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if self.is_enabled()
            && let Some(bytes) = reader.and_then(|reader| reader.artifact(discovery::KEY))
            && let Some(result) = discovery::Snapshot::restore(&bytes, context, store)
        {
            if let Some(startup) = self
                .startup
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_mut()
            {
                startup.discovery_restored = true;
            }
            return result;
        }
        let observed = probes::ProbeStore::new(store);
        let (resolver, files) = fresh(&observed);
        if let Some(startup) = self
            .startup
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_mut()
        {
            startup.discovery = discovery::Snapshot::capture(context, &resolver, &files, observed);
        }
        (resolver, files)
    }

    pub(super) fn stop(&self) {
        self.target.stop();
    }

    pub(super) fn is_enabled(&self) -> bool {
        self.target.enabled()
    }

    pub(super) fn covers(&self, uri: &crate::Uri) -> bool {
        self.roots
            .iter()
            .any(|root| crate::uri_under_folder(uri.as_str(), root))
    }

    pub(super) fn matches(&self, analysis: &crate::ScanAnalysisInputs) -> bool {
        self.analysis.pack_key == analysis.pack_key
            && self.analysis.resource == analysis.resource
            && self.analysis.folder_resources == analysis.folder_resources
    }

    pub(super) fn recording_scan(&self) -> bool {
        self.startup
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some()
    }

    fn view_context(&self, uri: &crate::Uri, dialect: &str, namespace: &str) -> u128 {
        fingerprint(&(
            self.context.to_le_bytes(),
            dialect,
            namespace,
            self.analysis.resource_for(uri),
        ))
    }

    pub(super) fn restore(
        &self,
        key: &str,
        uri: &str,
        text: &str,
        source_hash: u128,
        context: u128,
        store: &dyn SourceStore,
    ) -> Result<tcl_lsp_core::workspace_index::DiskIndexSeed, persistence::Miss> {
        if !self.is_enabled() {
            return Err(persistence::Miss::Absent);
        }
        let reader = self
            .reader
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        reader.ok_or(persistence::Miss::Absent)?.restore(
            key,
            uri,
            text,
            source_hash,
            context,
            store,
        )
    }

    pub(super) fn rehome_views(
        self: &Arc<Self>,
        store: &Arc<dyn SourceStore>,
        uri: &crate::Uri,
        text: &str,
        dialect: &str,
        namespaces: &[String],
        analyse: &ViewAnalyser,
    ) -> (Vec<tcl_lsp_core::workspace_index::DiskIndexSeed>, usize) {
        if !self.is_enabled() || !self.recording_scan() {
            return (namespaces.iter().map(|ns| analyse(text, ns)).collect(), 0);
        }
        let Some(path) = uri.to_file_path() else {
            return (namespaces.iter().map(|ns| analyse(text, ns)).collect(), 0);
        };
        let Some(source_hash) = matching_disk_hash(store.as_ref(), &path, text) else {
            return (namespaces.iter().map(|ns| analyse(text, ns)).collect(), 0);
        };
        let mut entries = BTreeMap::new();
        let mut inventory = Vec::new();
        let mut restored = 0;
        let views = namespaces
            .iter()
            .map(|ns| {
                let key = format!("view:{}\0{ns}", uri.as_str());
                inventory.push(key.clone());
                let context = self.view_context(uri, dialect, ns);
                if let Ok(seed) = self.restore(
                    &key,
                    uri.as_str(),
                    text,
                    source_hash,
                    context,
                    store.as_ref(),
                ) {
                    restored += 1;
                    return seed;
                }
                let seed = analyse(text, ns);
                let replay = view_replay(
                    path.to_path_buf(),
                    Arc::clone(store),
                    text,
                    ns.clone(),
                    context,
                    Arc::clone(analyse),
                );
                entries.insert(
                    key,
                    (
                        Fact {
                            seed: Arc::new(seed.clone()),
                            text: Arc::from(text),
                            source_hash,
                            context,
                            probes: Some(Vec::new()),
                        },
                        Some(replay),
                    ),
                );
                seed
            })
            .collect();
        if let Some(write) = self
            .startup
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_mut()
        {
            write.entries.extend(entries);
            write.inventory.extend(inventory);
            write.views_restored += restored;
            write.views_analysed += namespaces.len() - restored;
        }
        (views, restored)
    }
}

impl crate::Backend {
    pub(super) fn index_session_activity(&self) -> serde_json::Value {
        let session = self
            .workspace_cache_refresh
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::json!({
            "librariesSinceStart": {
                "restored": session.library_restored,
                "analysed": session.library_analysed,
            },
            "lastSpecTclLoad": session.spec_tcl.map(|(restored, queued)| serde_json::json!({"restored": restored, "queued": queued})),
        })
    }

    pub(super) fn queue_source_views(
        &self,
        cache: &ScanCache,
        uri: &crate::Uri,
        doc: &crate::DocumentState,
        views: impl IntoIterator<Item = (impl AsRef<str>, DiskIndexSeed)>,
        analyse: &ViewAnalyser,
    ) {
        let Some(path) = uri.to_file_path().filter(|_| cache.covers(uri)) else {
            return;
        };
        let mut job = writer::Job::new(Arc::clone(&cache.target));
        for (namespace, seed) in views {
            let namespace = namespace.as_ref();
            let context = cache.view_context(uri, &doc.dialect, namespace);
            let replay = view_replay(
                path.to_path_buf(),
                Arc::clone(&self.store),
                &doc.text,
                namespace.to_owned(),
                context,
                Arc::clone(analyse),
            );
            let task = ViewRefresh {
                path: path.to_path_buf(),
                store: Arc::clone(&self.store),
                text: Arc::clone(&doc.text),
                seed: Arc::new(seed),
                context,
            };
            job.rows.insert(
                format!("view:{}\0{namespace}", uri.as_str()),
                writer::Pending::VerifyView(task, replay),
            );
        }
        self.workspace_cache_refresh
            .writer
            .enqueue(job, &self.client);
    }

    pub(super) async fn index_write_permission(
        &self,
    ) -> Option<Arc<std::sync::atomic::AtomicBool>> {
        if persistence::disabled() {
            return None;
        }
        self.workspace_scan_persist_index.lock().await.clone()
    }

    pub(super) async fn prepare_workspace_cache(
        &self,
        folders: &[crate::Uri],
        packs: &tcl_spectcl::PackSet,
        analysis: &crate::ScanAnalysisInputs,
        permission: Option<Arc<std::sync::atomic::AtomicBool>>,
        rebuild: bool,
    ) -> Option<Arc<ScanCache>> {
        let permission = permission?;
        let diagnostics_overlay = tcl_spectcl::hooks::plan_for(packs)
            .is_empty()
            .then_some(packs.key);
        let paths = packs.files();
        let store = Arc::clone(&self.store);
        let packs = crate::rt::spawn_blocking(move || {
            let recording = probes::ProbeStore::bytes_only(store.as_ref());
            for path in paths {
                let _ = SourceStore::read(&recording, &path);
            }
            recording
                .into_file_probes()
                .map(|probes| fingerprint(&probes).to_string())
        })
        .await
        .ok()
        .flatten()?;
        let open = open_workspace(
            folders
                .iter()
                .filter(|uri| uri.to_file_path().is_some())
                .map(|uri| uri.as_str().to_owned())
                .collect(),
            serde_json::json!({
                "inputs": analysis.resource,
                "packKey": analysis.pack_key,
                "packFingerprint": packs,
            }),
            analysis.clone(),
            permission,
            rebuild,
            diagnostics_overlay,
        );
        open.await
    }

    /// The transport uses this to keep optional disk work away from foreground requests.
    #[must_use]
    pub fn index_activity(&self) -> Arc<IndexActivity> {
        Arc::clone(&self.workspace_cache_refresh.writer.activity)
    }

    pub(super) async fn publish_workspace_cache(
        &self,
        cache: &Arc<ScanCache>,
        elapsed: std::time::Duration,
    ) {
        let reader = cache
            .reader
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let evidence = reader.and_then(|reader| reader.artifact(evidence::KEY));
        let overrides = self.document_dialect_override_snapshot().await;
        let Some(mut write) = cache
            .startup
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        else {
            return;
        };
        if !cache.is_enabled() {
            return;
        }
        let mut active = self.workspace_index_cache.lock().await;
        if !cache.is_enabled() {
            return;
        }
        if let Some(previous) = active.replace(Arc::clone(cache)) {
            previous.stop();
        }
        drop(active);
        let mut job = writer::Job::new_at_generation(
            Arc::clone(&cache.target),
            cache.target.observed_epoch(),
            cache.startup_generation,
        );
        job.used = write.restored != 0 || write.views_restored != 0;
        if write.analysed != 0 && write.restored == 0 {
            job.rebuild_ms = elapsed_ms(elapsed);
        }
        let replay = workspace_replay(cache, Arc::clone(&self.store), overrides);
        job.rows = std::mem::take(&mut write.entries)
            .into_iter()
            .map(|(key, (fact, fallback))| {
                let fallback = fallback.unwrap_or_else(|| Arc::clone(&replay));
                (key, writer::Pending::Ready(fact, Some(fallback)))
            })
            .collect();
        job.inventory = Some(std::mem::take(&mut write.inventory));
        job.replace = cache.rebuild;
        job.context = Some((cache.context, cache.context_description.clone()));
        if let Some(discovery) = write.discovery.take() {
            job.insert_artifact(
                discovery::KEY,
                writer::PendingArtifact::Deferred(Box::new(move || discovery.encode())),
            );
        }
        let trees = std::mem::take(
            &mut *cache
                .item_trees
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        job.insert_artifact(
            persistence::ITEM_TREES,
            writer::PendingArtifact::Deferred(Box::new(move || trees.encode())),
        );
        let report = ScanReport {
            saved: 0,
            stats: write,
            destination: Arc::clone(&cache.report),
        };
        report.record_scan(cache, elapsed);
        job.report = Some(report);
        self.workspace_cache_refresh
            .writer
            .enqueue(job, &self.client);
        let evidence = evidence::EvidenceCache::new(
            Arc::clone(&cache.target),
            self.workspace_cache_refresh.writer.clone(),
            self.client.clone(),
            Arc::clone(&self.store),
            cache.roots.clone(),
            cache.diagnostics_overlay,
            evidence,
        );
        self.db.lock().await.set_call_site_snapshots(
            evidence.map(|cache| Arc::new(cache) as Arc<dyn tcl_lsp_db::CallSiteSnapshots>),
        );
        self.drain_workspace_refresh_paths(cache).await;
    }

    /// Saved tabs also participate in startup's class-factory query. Admit
    /// their exact on-disk analysis text so the query can reuse their trees.
    pub(super) async fn remember_open_item_tree_sources(&self, cache: &ScanCache) {
        let opened: Vec<_> = self
            .documents
            .lock("remember_open_item_tree_sources")
            .await
            .iter()
            .filter(|(uri, _)| cache.covers(uri))
            .filter_map(|(uri, doc)| {
                Some((uri.to_file_path()?.into_owned(), Arc::clone(&doc.text)))
            })
            .collect();
        if opened.is_empty() {
            return;
        }
        let store = Arc::clone(&self.store);
        let trees = Arc::clone(&cache.item_trees);
        let _ = crate::rt::spawn_blocking(move || {
            for (path, text) in opened {
                let Some(name) = path.to_str() else { continue };
                let Ok((disk, _)) = store.read_source(&path) else {
                    continue;
                };
                if disk.as_str() == text.as_ref() {
                    trees
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .remember_disk(name, &tcl_lexer::normalise_lone_cr(&text));
                }
            }
        })
        .await;
    }

    pub(super) async fn schedule_workspace_cache_refresh<'a>(
        &self,
        uris: impl IntoIterator<Item = &'a crate::Uri>,
    ) {
        if self.index_write_permission().await.is_none() {
            return;
        }
        self.workspace_cache_refresh.queue(uris);
        let cache = self.workspace_index_cache.lock().await.clone();
        if let Some(cache) = cache {
            self.drain_workspace_refresh_paths(&cache).await;
        }
    }

    async fn drain_workspace_refresh_paths(&self, cache: &Arc<ScanCache>) {
        if !cache.is_enabled() {
            return;
        }
        let paths = self.workspace_cache_refresh.flush_paths();
        if paths.is_empty() {
            return;
        }
        let replay = workspace_replay(
            cache,
            Arc::clone(&self.store),
            self.document_dialect_override_snapshot().await,
        );
        let mut job = writer::Job::new(Arc::clone(&cache.target));
        for path in paths {
            if let Some(uri) = crate::canonical_file_uri(&path)
                && cache.covers(&uri)
            {
                job.rows.insert(
                    uri.as_str().to_owned(),
                    writer::Pending::ReadDisk(Arc::clone(&replay)),
                );
            }
        }
        if !job.rows.is_empty() {
            self.workspace_cache_refresh
                .writer
                .enqueue(job, &self.client);
        }
    }

    pub(super) fn queue_watched_facts(
        &self,
        cache: &Arc<ScanCache>,
        overrides: Option<Arc<std::collections::HashMap<String, String>>>,
        facts: impl IntoIterator<Item = (String, Fact)>,
        removed: &[crate::Uri],
    ) {
        let mut job = writer::Job::new(Arc::clone(&cache.target));
        job.rows.extend(
            removed
                .iter()
                .filter(|uri| cache.covers(uri))
                .map(|uri| (uri.as_str().to_owned(), writer::Pending::Remove)),
        );
        let replay =
            overrides.map(|overrides| workspace_replay(cache, Arc::clone(&self.store), overrides));
        job.rows.extend(
            facts
                .into_iter()
                .map(|(key, fact)| (key, writer::Pending::Ready(fact, replay.clone()))),
        );
        if !job.rows.is_empty() {
            self.workspace_cache_refresh
                .writer
                .enqueue(job, &self.client);
        }
    }

    pub(super) async fn flush_workspace_cache(&self) {
        self.workspace_cache_refresh
            .writer
            .flush_ready(&self.client)
            .await;
    }

    pub(super) async fn drop_saved_indexes(&self) -> Result<usize, String> {
        let lane = self.workspace_cache_refresh.writer.exclusive().await;
        let clear = crate::rt::spawn_blocking(persistence::SavedIndexClear::begin)
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        let generation = clear.generation();
        let permission = {
            let mut current = self.workspace_scan_persist_index.lock().await;
            current.as_mut().map(|previous| {
                previous.store(false, std::sync::atomic::Ordering::Release);
                *previous = Arc::new(std::sync::atomic::AtomicBool::new(true));
                Arc::clone(previous)
            })
        };
        self.workspace_cache_refresh.flush_paths();
        {
            let mut active = self.workspace_index_cache.lock().await;
            if let Some(cache) = active.take() {
                cache.stop();
                // Later edits may be saved again. They cannot reach disk
                // until the clear releases the writer lane.
                *active = permission.map(|permission| {
                    Arc::new(ScanCache {
                        target: Arc::new(cache.target.renewed(permission, generation)),
                        reader: Mutex::new(None),
                        item_trees: Arc::default(),
                        context: cache.context,
                        context_description: cache.context_description.clone(),
                        analysis: cache.analysis.clone(),
                        report: Arc::clone(&cache.report),
                        read_status: cache.read_status,
                        startup: Mutex::new(None),
                        startup_generation: Some(generation),
                        rebuild: false,
                        roots: cache.roots.clone(),
                        diagnostics_overlay: cache.diagnostics_overlay,
                    })
                });
            }
        }
        self.workspace_cache_refresh.writer.discard_revoked();
        let report = crate::rt::spawn_blocking(move || {
            // The blocking task keeps its place even if the client cancels.
            let _lane = lane;
            clear.finish()
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
        if report.failures.is_empty() {
            return Ok(report.cleared);
        }
        let failed = report.failures.len();
        for (path, error) in report.failures {
            self.client
                .log_message(
                    crate::MessageType::WARNING,
                    format!("index: could not clear {} ({error})", path.display()),
                )
                .await;
        }
        Err(format!(
            "Cleared {} index databases. Could not clear {failed}. See the language server log.",
            report.cleared
        ))
    }
}

impl crate::Backend {
    pub(super) async fn read_library_batch(
        &self,
        files: Vec<PathBuf>,
        expected: std::collections::HashMap<crate::Uri, crate::LibrarySnapshot>,
    ) -> (
        Vec<PathBuf>,
        Vec<crate::LibraryIndexFile>,
        crate::LibraryChecks,
    ) {
        let permission = self.index_write_permission().await;
        let inputs = LibraryInputs {
            folders: self.workspace_folder_urls().await,
            open: self
                .documents
                .lock("merge_library_files")
                .await
                .keys()
                .cloned()
                .collect(),
            analysis: crate::ScanAnalysisInputs {
                folder_dialects: self.folder_dialect_overrides().await,
                default_dialect: self.session_dialect().await,
                pack_key: self.spec_packs().await.key,
                resource: self.resource_analyser_inputs(None).await,
                folder_resources: Vec::new(),
            },
            overrides: self.document_dialect_override_snapshot().await,
            permission: permission.clone(),
        };
        let store: Arc<dyn SourceStore> = if permission.is_some() {
            Arc::new(ScanProbes::new(Arc::clone(&self.store)))
        } else {
            Arc::clone(&self.store)
        };
        let replay_store = Arc::clone(&self.store);
        let scanning = crate::rt::spawn_blocking(move || {
            scan_libraries(&store, &replay_store, files, &inputs, &expected)
        });
        let Ok(report) = crate::transport_liveness::await_outside_request_admission(scanning).await
        else {
            return (Vec::new(), Vec::new(), crate::LibraryChecks::new());
        };
        let restored = report.restored;
        let analysed = report.files.len() - restored;
        if permission.is_some() {
            let mut session = self
                .workspace_cache_refresh
                .session
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            session.library_restored = session.library_restored.saturating_add(restored);
            session.library_analysed = session.library_analysed.saturating_add(analysed);
        }
        for cache in report.databases.into_values() {
            if !cache.job.rows.is_empty() || cache.job.used {
                self.workspace_cache_refresh
                    .writer
                    .enqueue(cache.job, &self.client);
            }
        }
        if permission.is_some() && (restored != 0 || analysed != 0) {
            self.client
                .log_message(
                    crate::MessageType::LOG,
                    format!("index: library restored={restored}, analysed={analysed}"),
                )
                .await;
        }
        (report.fallback, report.files, report.unchanged)
    }
}
