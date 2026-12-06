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
    persistence::{self, IndexCache, IndexReader, Probe},
};

use crate::vfs::{DirEntry, Metadata, SourceStore};

mod prebuild;
mod writer;
pub use prebuild::build_library_indexes;
pub(super) use writer::Fact;
pub use writer::IndexActivity;

pub(super) struct PackCache {
    permission: Arc<std::sync::atomic::AtomicBool>,
    rebuild: bool,
}

pub(super) struct PackCacheResult {
    jobs: Vec<writer::Job>,
    restored: usize,
}

pub(super) fn load_cached_packs(
    cache: Option<PackCache>,
    load: impl FnOnce() -> tcl_spectcl::PackSet,
) -> (tcl_spectcl::PackSet, Option<PackCacheResult>) {
    use tcl_spectcl::cache::{EVALUATED_FORMAT_VERSION, EVALUATED_NAMESPACE};
    let Some(cache) = cache else {
        return (load(), None);
    };
    let database_for = |path: &Path| {
        let canonical = std::fs::canonicalize(path).ok();
        IndexCache::artifact_path(
            EVALUATED_NAMESPACE,
            EVALUATED_FORMAT_VERSION,
            canonical.as_deref().unwrap_or(path),
        )
    };
    let (packs, report) =
        tcl_spectcl::cache::with_evaluated_cache(database_for, cache.rebuild, load);
    let jobs = report
        .pending
        .into_iter()
        .map(|artifact| {
            let target = writer::Target::new(
                artifact.database,
                Arc::clone(&cache.permission),
                artifact.epoch,
            )
            .with_source(CacheSource::Artifact {
                namespace: EVALUATED_NAMESPACE,
                version: EVALUATED_FORMAT_VERSION,
                file: artifact.source,
                name: artifact.pack_name,
                vocabulary: artifact.vocabulary_version,
            });
            let mut job = writer::Job::new(Arc::new(target));
            let snapshot = artifact.snapshot;
            job.artifacts.insert(
                artifact.key,
                writer::PendingArtifact::Deferred(Box::new(move || snapshot.encode())),
            );
            job
        })
        .collect();
    (
        packs,
        Some(PackCacheResult {
            jobs,
            restored: report.restored,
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
        Some(PackCache {
            permission,
            rebuild,
        })
    }

    pub(super) async fn publish_pack_cache(&self, result: Option<PackCacheResult>) {
        let Some(PackCacheResult { jobs, restored }) = result else {
            return;
        };
        let queued = jobs.len();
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
        let revision = tcl_version::FULL_COMMIT;
        serde_json::json!({
            "program": "tcl-lsp-server",
            "version": tcl_version::VERSION,
            "gitCommit": (!revision.is_empty()).then_some(revision),
            "profile": tcl_version::PROFILE,
            "target": tcl_version::TARGET,
            "rustc": tcl_version::RUSTC_VERSION,
            "executable": std::env::current_exe().ok().map(|path| path.display().to_string()),
            "buildId": persistence::build_identity(),
            "platform": {
                "os": std::env::consts::OS,
                "osVersion": runtime_os_version(),
                "cpuArchitecture": std::env::consts::ARCH,
            },
        })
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
                name,
                vocabulary,
            } => serde_json::json!({
                "kind": "artifact", "namespace": namespace, "formatVersion": version,
                "file": file.to_string_lossy(), "name": name, "specTclVersion": vocabulary,
            }),
        };
        producer
    }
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

#[derive(Debug)]
pub(super) struct RecordingStore<'a> {
    inner: &'a dyn SourceStore,
    reads: Mutex<BTreeMap<String, Probe>>,
}

impl<'a> RecordingStore<'a> {
    pub(super) fn new(inner: &'a dyn SourceStore) -> Self {
        Self {
            inner,
            reads: Mutex::default(),
        }
    }

    pub(super) fn probes(self) -> Vec<Probe> {
        self.reads
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .into_values()
            .collect()
    }
}

impl SourceStore for RecordingStore<'_> {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let bytes = self.inner.read(path);
        let key = path.to_string_lossy().into_owned();
        let probe = Probe::new(key.clone(), bytes.as_deref().ok());
        self.reads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, probe);
        bytes
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        String::from_utf8(self.read(path)?)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        self.inner.read_dir(path)
    }
    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.inner.metadata(path)
    }
    fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        self.inner.write(path, contents)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.inner.create_dir_all(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.inner.canonicalize(path)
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

impl SourceStore for ScanProbes {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        if !path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".tcl.stubs"))
        {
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
    reader: Option<IndexReader>,
    target: Arc<writer::Target>,
    pub(super) context: u128,
    context_description: String,
    analysis: crate::ScanAnalysisInputs,
    pub(super) report: Arc<Mutex<serde_json::Value>>,
    pub(super) startup: Mutex<Option<ScanWrite>>,
    rebuild: bool,
    roots: Vec<String>,
}

pub(super) fn fingerprint(value: &impl serde::Serialize) -> u128 {
    persistence::digest(&serde_json::to_vec(value).expect("serialisable index inputs"))
}

async fn open_workspace(
    roots: Vec<String>,
    inputs: serde_json::Value,
    analysis: crate::ScanAnalysisInputs,
    permission: Arc<std::sync::atomic::AtomicBool>,
    rebuild: bool,
) -> Option<Arc<ScanCache>> {
    crate::rt::spawn_blocking(move || {
        if !permission.load(std::sync::atomic::Ordering::Acquire) {
            return None;
        }
        let path = IndexCache::workspace_path(roots.iter().map(String::as_str))?;
        let reader = IndexReader::open(&path).ok();
        let epoch = reader.as_ref().and_then(|db| db.epoch().ok());
        Some(Arc::new(ScanCache {
            target: Arc::new(
                writer::Target::new(path, permission, epoch)
                    .with_source(CacheSource::Workspace(roots.clone())),
            ),
            reader: if rebuild { None } else { reader },
            context: fingerprint(&(&inputs["packKey"], &inputs["packFingerprint"])),
            context_description: inputs.to_string(),
            analysis,
            report: Arc::default(),
            startup: Mutex::new(Some(ScanWrite::default())),
            rebuild,
            roots,
        }))
    })
    .await
    .ok()
    .flatten()
}

#[derive(Default)]
pub(super) struct ScanWrite {
    pub(super) entries: BTreeMap<String, Fact>,
    pub(super) restored: usize,
    pub(super) analysed: usize,
    pub(super) misses: BTreeMap<persistence::Miss, usize>,
    pub(super) inventory: BTreeSet<String>,
    pub(super) views_restored: usize,
    pub(super) views_analysed: usize,
}

pub(super) struct ScanReport {
    pub(super) stats: ScanWrite,
    pub(super) destination: Arc<Mutex<serde_json::Value>>,
    pub(super) saved: usize,
}

impl ScanReport {
    fn finish(self) -> String {
        let write = self.stats;
        let saved = self.saved;
        *self
            .destination
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = serde_json::json!({
            "restored": write.restored, "analysed": write.analysed,
            "viewsRestored": write.views_restored, "viewsAnalysed": write.views_analysed,
            "saved": saved,
            "misses": write.misses.iter().map(|(reason, count)| (format!("{reason:?}"), count))
                .collect::<BTreeMap<_, _>>(),
        });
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

#[derive(Default)]
pub(super) struct WorkspaceCacheRefresh {
    writer: writer::Writer,
    pending: Mutex<BTreeSet<PathBuf>>,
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

pub(super) struct DiskRefresh {
    cache: Arc<ScanCache>,
    path: PathBuf,
    store: Arc<dyn SourceStore>,
    overrides: Arc<std::collections::HashMap<String, String>>,
}

impl DiskRefresh {
    fn read(&self) -> Option<writer::Pending> {
        let inputs = crate::WorkspaceScanInputs {
            files: Vec::new(),
            open: std::collections::HashSet::new(),
            analysis: self.cache.analysis.clone(),
            cache: Some(Arc::clone(&self.cache)),
        };
        match crate::Backend::scan_workspace_file(
            &self.path,
            &inputs,
            &self.overrides,
            self.store.as_ref(),
        ) {
            Some(file) => file.fact.map(writer::Pending::Ready),
            None => Some(writer::Pending::Remove),
        }
    }
}

pub(super) struct ViewRefresh {
    path: PathBuf,
    store: Arc<dyn SourceStore>,
    text: Arc<str>,
    seed: Arc<DiskIndexSeed>,
    context: u128,
}

impl ViewRefresh {
    fn read(&self) -> Option<Fact> {
        let source_hash = matching_disk_hash(self.store.as_ref(), &self.path, &self.text)?;
        Some(Fact {
            seed: Arc::clone(&self.seed),
            text: Arc::clone(&self.text),
            source_hash,
            context: self.context,
            probes: Vec::new(),
        })
    }
}

fn matching_disk_hash(store: &dyn SourceStore, path: &Path, text: &str) -> Option<u128> {
    let bytes = store.read(path).ok()?;
    let (decoded, _) = tcl_lsp_core::source_decode::decode_source(&bytes);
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
}

/// Use the physical installation as the cache family. Per-file validation
/// handles releases and edits without hashing the entire library on a request.
fn open_library(
    store: &dyn SourceStore,
    root: &Path,
    permission: Arc<std::sync::atomic::AtomicBool>,
) -> Option<LibraryCache> {
    let db_path = library_cache_path(store, root)?;
    let reader = IndexReader::open(&db_path).ok();
    let epoch = reader.as_ref().and_then(|db| db.epoch().ok());
    let target = writer::Target::new(db_path, permission, epoch)
        .with_source(CacheSource::Library(root.to_path_buf()));
    Some(LibraryCache {
        reader,
        job: writer::Job::new(Arc::new(target)),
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
            return (Arc::new(seed), true);
        }
        let fact = self.fact(store, inputs, context);
        let seed = Arc::clone(&fact.seed);
        cache
            .job
            .rows
            .insert(relative.to_owned(), writer::Pending::Ready(fact));
        (seed, false)
    }

    fn fact(
        &self,
        store: &dyn SourceStore,
        inputs: &crate::ScanAnalysisInputs,
        context: u128,
    ) -> Fact {
        let recording = RecordingStore::new(store);
        Fact {
            seed: Arc::new(self.analyse(inputs, |path| recording.read_to_string(path))),
            text: Arc::from(self.text),
            source_hash: self.source_hash,
            context,
            probes: recording.probes(),
        }
    }
}

fn scan_libraries(
    store: &dyn SourceStore,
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
        let Some(root) = library_root(store, &path) else {
            batch.fallback.push(path);
            continue;
        };
        let Ok(bytes) = store.read(&path) else {
            continue;
        };
        let (raw, _) = tcl_lsp_core::source_decode::decode_source(&bytes);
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
                    let cache = open_library(store, slot.key(), Arc::clone(permission))?;
                    Some(slot.insert(cache))
                }
            }
        });
        let (seed, restored) = match (cache, relative) {
            (Some(cache), Some(relative)) => {
                source.restore_or_analyse(store, &inputs.analysis, cache, &relative)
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
        self.reader
            .as_ref()
            .ok_or(persistence::Miss::Absent)?
            .restore(key, uri, text, source_hash, context, store)
    }

    pub(super) fn rehome_views(
        self: &Arc<Self>,
        store: &dyn SourceStore,
        uri: &crate::Uri,
        text: &str,
        dialect: &str,
        namespaces: &[String],
        analyse: &impl Fn(&str) -> tcl_lsp_core::workspace_index::DiskIndexSeed,
    ) -> (Vec<tcl_lsp_core::workspace_index::DiskIndexSeed>, usize) {
        if !self.is_enabled() || !self.recording_scan() {
            return (namespaces.iter().map(|ns| analyse(ns)).collect(), 0);
        }
        let source_hash = uri
            .to_file_path()
            .and_then(|path| matching_disk_hash(store, &path, text));
        let Some(source_hash) = source_hash else {
            return (namespaces.iter().map(|ns| analyse(ns)).collect(), 0);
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
                if let Ok(seed) =
                    self.restore(&key, uri.as_str(), text, source_hash, context, store)
                {
                    restored += 1;
                    return seed;
                }
                let seed = analyse(ns);
                entries.insert(
                    key,
                    Fact {
                        seed: Arc::new(seed.clone()),
                        text: Arc::from(text),
                        source_hash,
                        context,
                        probes: Vec::new(),
                    },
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
    pub(super) fn queue_source_views(
        &self,
        cache: &ScanCache,
        uri: &crate::Uri,
        doc: &crate::DocumentState,
        views: impl IntoIterator<Item = (impl AsRef<str>, DiskIndexSeed)>,
    ) {
        let Some(path) = uri.to_file_path().filter(|_| cache.covers(uri)) else {
            return;
        };
        let mut job = writer::Job::new(Arc::clone(&cache.target));
        for (namespace, seed) in views {
            let namespace = namespace.as_ref();
            let task = ViewRefresh {
                path: path.to_path_buf(),
                store: Arc::clone(&self.store),
                text: Arc::clone(&doc.text),
                seed: Arc::new(seed),
                context: cache.view_context(uri, &doc.dialect, namespace),
            };
            job.rows.insert(
                format!("view:{}\0{namespace}", uri.as_str()),
                writer::Pending::VerifyView(task),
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
        let paths = packs.files();
        let store = Arc::clone(&self.store);
        let packs = crate::rt::spawn_blocking(move || {
            let recording = RecordingStore::new(store.as_ref());
            for path in paths {
                let _ = SourceStore::read(&recording, &path);
            }
            fingerprint(&recording.probes()).to_string()
        })
        .await
        .ok();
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
        );
        open.await
    }

    /// The transport uses this to keep optional disk work away from foreground requests.
    #[must_use]
    pub fn index_activity(&self) -> Arc<IndexActivity> {
        Arc::clone(&self.workspace_cache_refresh.writer.activity)
    }

    pub(super) async fn publish_workspace_cache(&self, cache: &Arc<ScanCache>) {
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
        let mut job = writer::Job::new(Arc::clone(&cache.target));
        job.rows = std::mem::take(&mut write.entries)
            .into_iter()
            .map(|(key, fact)| (key, writer::Pending::Ready(fact)))
            .collect();
        job.inventory = Some(std::mem::take(&mut write.inventory));
        job.replace = cache.rebuild;
        job.context = Some((cache.context, cache.context_description.clone()));
        job.report = Some(ScanReport {
            saved: 0,
            stats: write,
            destination: Arc::clone(&cache.report),
        });
        self.workspace_cache_refresh
            .writer
            .enqueue(job, &self.client);
        self.drain_workspace_refresh_paths(cache).await;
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
        let overrides = self.document_dialect_override_snapshot().await;
        let mut job = writer::Job::new(Arc::clone(&cache.target));
        for path in paths {
            if let Some(uri) = crate::canonical_file_uri(&path)
                && cache.covers(&uri)
            {
                job.rows.insert(
                    uri.as_str().to_owned(),
                    writer::Pending::ReadDisk(DiskRefresh {
                        cache: Arc::clone(cache),
                        path,
                        store: Arc::clone(&self.store),
                        overrides: Arc::clone(&overrides),
                    }),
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
        cache: &ScanCache,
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
        job.rows.extend(
            facts
                .into_iter()
                .map(|(key, fact)| (key, writer::Pending::Ready(fact))),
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
                        target: Arc::new(cache.target.renewed(permission)),
                        reader: None,
                        context: cache.context,
                        context_description: cache.context_description.clone(),
                        analysis: cache.analysis.clone(),
                        report: Arc::clone(&cache.report),
                        startup: Mutex::new(None),
                        rebuild: false,
                        roots: cache.roots.clone(),
                    })
                });
            }
        }
        self.workspace_cache_refresh.writer.discard_revoked();
        let report = crate::rt::spawn_blocking(move || {
            // The blocking task keeps its place even if the client cancels.
            let _lane = lane;
            persistence::drop_saved_indexes()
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
        let store = ScanProbes::new(Arc::clone(&self.store));
        let scanning =
            crate::rt::spawn_blocking(move || scan_libraries(&store, files, &inputs, &expected));
        let Ok(report) = crate::transport_liveness::await_outside_request_admission(scanning).await
        else {
            return (Vec::new(), Vec::new(), crate::LibraryChecks::new());
        };
        let restored = report.restored;
        let analysed = report.files.len() - restored;
        for cache in report.databases.into_values() {
            if !cache.job.rows.is_empty() {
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
