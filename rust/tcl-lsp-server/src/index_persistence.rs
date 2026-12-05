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
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tcl_lsp_core::workspace_index::{
    DiskIndexSeed,
    persistence::{self, Entry, IndexCache, Probe},
};

use crate::vfs::{DirEntry, Metadata, SourceStore};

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

pub(super) struct ScanCache {
    pub(super) db: Arc<IndexCache>,
    pub(super) context: u128,
    pub(super) context_description: String,
    pub(super) analysis: crate::ScanAnalysisInputs,
    pub(super) report: Mutex<serde_json::Value>,
    pub(super) startup: Mutex<Option<ScanWrite>>,
    pub(super) enabled: std::sync::atomic::AtomicBool,
    pub(super) restore_enabled: std::sync::atomic::AtomicBool,
    pub(super) rebuild: bool,
    permission: Arc<std::sync::atomic::AtomicBool>,
    roots: Vec<String>,
}

pub(super) fn fingerprint(value: &impl serde::Serialize) -> u128 {
    persistence::digest(&serde_json::to_vec(value).expect("serialisable index inputs"))
}

pub(super) async fn open_workspace(
    roots: Vec<String>,
    inputs: serde_json::Value,
    analysis: crate::ScanAnalysisInputs,
    permission: Arc<std::sync::atomic::AtomicBool>,
    rebuild: bool,
) -> Result<Option<Arc<ScanCache>>, String> {
    crate::rt::spawn_blocking(move || {
        if !permission.load(std::sync::atomic::Ordering::Acquire) {
            return Ok(None);
        }
        let Some(path) = IndexCache::workspace_path(roots.iter().map(String::as_str)) else {
            return Ok(None);
        };
        let (db, recovery) = IndexCache::open_recovering(&path)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        if let Some(reason) = recovery {
            eprintln!("index: workspace recovery ({reason})");
        }
        let context = fingerprint(&inputs);
        Ok(Some(Arc::new(ScanCache {
            db: Arc::new(db),
            context,
            context_description: inputs.to_string(),
            analysis,
            report: Mutex::default(),
            startup: Mutex::new(Some(ScanWrite::default())),
            enabled: std::sync::atomic::AtomicBool::new(true),
            restore_enabled: std::sync::atomic::AtomicBool::new(!rebuild),
            rebuild,
            permission,
            roots,
        })))
    })
    .await
    .map_err(|err| err.to_string())?
}

#[derive(Default)]
pub(super) struct ScanWrite {
    pub(super) entries: BTreeMap<String, Entry>,
    pub(super) restored: usize,
    pub(super) analysed: usize,
    pub(super) misses: BTreeMap<persistence::Miss, usize>,
    pub(super) inventory: BTreeSet<String>,
    pub(super) views_restored: usize,
    pub(super) views_analysed: usize,
}

#[derive(Default)]
pub(super) struct WorkspaceCacheRefresh {
    pending: Arc<Mutex<BTreeSet<PathBuf>>>,
    task: tokio::sync::Mutex<Option<crate::rt::JoinHandle<()>>>,
    gate: Arc<tokio::sync::Mutex<()>>,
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

    async fn cancel(&self) {
        if let Some(task) = self.task.lock().await.take() {
            task.abort();
        }
    }
}

struct CacheFlush {
    cache: Arc<ScanCache>,
    store: Arc<dyn SourceStore>,
    overrides: Arc<std::collections::HashMap<String, String>>,
    pending: Arc<Mutex<BTreeSet<PathBuf>>>,
    gate: Arc<tokio::sync::Mutex<()>>,
}

impl CacheFlush {
    async fn run(&self) -> Result<(), String> {
        let guard = Arc::clone(&self.gate).lock_owned().await;
        let cache = Arc::clone(&self.cache);
        let store = Arc::clone(&self.store);
        let overrides = Arc::clone(&self.overrides);
        let pending = Arc::clone(&self.pending);
        crate::rt::spawn_blocking(move || {
            // A cancelled timer may have started work already. Keep the
            // write lane until its blocking task has finished.
            let _guard = guard;
            if !cache.is_enabled() {
                return Ok(());
            }
            let paths = std::mem::take(
                &mut *pending
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            let inputs = crate::WorkspaceScanInputs {
                files: Vec::new(),
                open: std::collections::HashSet::new(),
                analysis: cache.analysis.clone(),
                cache: Some(Arc::clone(&cache)),
            };
            let mut removed = BTreeSet::new();
            let mut entries = BTreeMap::new();
            for path in &paths {
                let Some(uri) = crate::canonical_file_uri(path) else {
                    continue;
                };
                if !cache
                    .roots
                    .iter()
                    .any(|root| crate::uri_under_folder(uri.as_str(), root))
                {
                    continue;
                }
                if let Some(file) =
                    crate::Backend::scan_workspace_file(path, &inputs, &overrides, store.as_ref())
                {
                    if let Some(entry) = file.encoded {
                        entries.insert(uri.as_str().to_owned(), entry);
                    }
                } else {
                    removed.insert(uri.as_str().to_owned());
                }
            }
            if entries.is_empty() && removed.is_empty() {
                return Ok(());
            }
            match cache
                .db
                .write_delta(entries, &removed, || cache.is_enabled())
            {
                Ok(true) => Ok(()),
                Ok(false) => {
                    cache.stop();
                    Ok(())
                }
                Err(error) => {
                    pending
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .extend(paths);
                    Err(error.to_string())
                }
            }
        })
        .await
        .map_err(|error| error.to_string())?
    }
}

/// Identify the package directory that owns this implementation file. A
/// module may put its version in the filename and omit both index scripts.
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
        .is_some_and(|ext| ext == "tm")
        .then(|| parent.to_path_buf())
}

fn manifest(store: &dyn SourceStore, root: &Path) -> Option<u128> {
    let mut records = BTreeMap::new();
    let mut todo = vec![root.to_path_buf()];
    let mut directories = 0;
    while let Some(dir) = todo.pop() {
        // A library path can be misconfigured to point at a whole drive.
        // Abstain instead of treating a truncated walk as a content identity.
        directories += 1;
        if directories > 4096 || records.len() > 32_768 {
            return None;
        }
        for child in store.read_dir(&dir).ok()? {
            if child.is_dir {
                todo.push(child.path);
            } else if crate::is_tcl_source(&child.path)
                || child
                    .path
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("tclindex"))
            {
                let relative = child.path.strip_prefix(root).ok()?.to_str()?;
                let bytes = store.read(&child.path).ok()?;
                records.insert(relative.to_owned(), persistence::digest(&bytes).to_string());
            }
        }
    }
    Some(fingerprint(&records))
}

struct LibraryInputs {
    pub(super) folders: Vec<crate::Uri>,
    pub(super) open: std::collections::HashSet<crate::Uri>,
    pub(super) analysis: crate::ScanAnalysisInputs,
    pub(super) overrides: Arc<std::collections::HashMap<String, String>>,
    permission: Option<Arc<std::sync::atomic::AtomicBool>>,
}

struct LibraryWrite {
    pub(super) db: Arc<IndexCache>,
    pub(super) entries: BTreeMap<String, Entry>,
    predecessor: Option<IndexCache>,
}

struct LibraryBatch {
    files: Vec<crate::LibraryIndexFile>,
    unchanged: std::collections::HashSet<crate::Uri>,
    pub(super) fallback: Vec<PathBuf>,
    pub(super) errors: Vec<String>,
    pub(super) writes: Vec<LibraryWrite>,
    pub(super) restored: usize,
}

fn open_library(store: &dyn SourceStore, root: &Path, batch: &mut LibraryBatch) -> Option<usize> {
    let db_path = IndexCache::library_path(manifest(store, root)?)?;
    let (db, recovery) = match IndexCache::open_recovering(&db_path) {
        Ok(opened) => opened,
        Err(err) => {
            batch.errors.push(format!("{}: {err}", db_path.display()));
            return None;
        }
    };
    if let Some(reason) = recovery {
        batch.errors.push(reason);
    }
    let name = root.file_name()?.to_string_lossy();
    let family = name
        .split_once(|ch: char| ch.is_ascii_digit())
        .map_or(name.as_ref(), |(prefix, _)| {
            prefix.trim_end_matches(['-', '_'])
        });
    let predecessor = db.library_predecessor(&db_path, family).ok().flatten();
    let index = batch.writes.len();
    batch.writes.push(LibraryWrite {
        db: Arc::new(db),
        entries: BTreeMap::new(),
        predecessor,
    });
    Some(index)
}

struct LibrarySource<'a> {
    path: &'a Path,
    uri: crate::Uri,
    text: &'a str,
    dialect: &'a str,
    source_hash: u128,
}

impl LibrarySource<'_> {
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
        write: &mut LibraryWrite,
        relative: &str,
    ) -> (DiskIndexSeed, bool) {
        let sidecar = tcl_compiler::analyser::utils::find_sidecar_stubs(
            Some(self.path),
            self.dialect,
            |probe| store.read_to_string(probe),
        );
        let sidecar_hash = sidecar
            .as_ref()
            .map(|(_, text)| persistence::digest(text.as_bytes()).to_string());
        let context = fingerprint(&(
            inputs.pack_key,
            self.dialect,
            format!("{:?}", inputs.resource),
            sidecar_hash,
        ));
        let key = format!("{context:032x}/{relative}");
        let restore = |db: &IndexCache| {
            db.restore(
                &key,
                self.uri.as_str(),
                self.text,
                self.source_hash,
                context,
                store,
            )
            .ok()
        };
        if let Some(seed) = restore(&write.db) {
            return (seed, true);
        }
        let saved = write.predecessor.as_ref().and_then(restore);
        let restored = saved.is_some();
        let seed = saved.unwrap_or_else(|| {
            self.analyse(inputs, |probe| {
                sidecar
                    .as_ref()
                    .filter(|(path, _)| probe == path)
                    .map(|(_, value)| value.clone())
                    .ok_or(io::ErrorKind::NotFound.into())
            })
        });
        if let Some(entry) = Entry::encode(&seed, self.text, self.source_hash, context, Vec::new())
        {
            write.entries.insert(key, entry);
        }
        (seed, restored)
    }
}

fn scan_libraries(
    store: &dyn SourceStore,
    paths: Vec<PathBuf>,
    inputs: &LibraryInputs,
    expected: &std::collections::HashMap<crate::Uri, Arc<str>>,
) -> LibraryBatch {
    let mut batch = LibraryBatch {
        files: Vec::new(),
        unchanged: std::collections::HashSet::new(),
        fallback: Vec::new(),
        errors: Vec::new(),
        writes: Vec::new(),
        restored: 0,
    };
    let mut databases: BTreeMap<PathBuf, Option<usize>> = BTreeMap::new();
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
        let Some(root) = library_root(store, &path) else {
            batch.fallback.push(path);
            continue;
        };
        let Ok(bytes) = store.read(&path) else {
            continue;
        };
        let (raw, _) = tcl_lsp_core::source_decode::decode_source(&bytes);
        let text = tcl_lexer::normalise_lone_cr(&raw);
        if expected.get(&uri).is_some_and(|saved| **saved == *text) {
            batch.unchanged.insert(uri);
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
        let cache = inputs
            .permission
            .as_ref()
            .is_some_and(|permission| permission.load(std::sync::atomic::Ordering::Acquire))
            .then(|| {
                *databases
                    .entry(root.clone())
                    .or_insert_with(|| open_library(store, &root, &mut batch))
            })
            .flatten();
        let relative = path.strip_prefix(&root).ok().and_then(Path::to_str);
        let (seed, restored) = match (cache, relative) {
            (Some(index), Some(relative)) => source.restore_or_analyse(
                store,
                &inputs.analysis,
                &mut batch.writes[index],
                relative,
            ),
            _ => (
                source.analyse(&inputs.analysis, |path| store.read_to_string(path)),
                false,
            ),
        };
        batch.restored += usize::from(restored);
        batch.files.push(crate::LibraryIndexFile {
            uri: source.uri,
            text: Arc::from(text.as_ref()),
            seed,
        });
    }
    batch
}

impl ScanCache {
    pub(super) fn stop(&self) {
        self.enabled
            .store(false, std::sync::atomic::Ordering::Release);
    }

    pub(super) fn is_enabled(&self) -> bool {
        self.enabled.load(std::sync::atomic::Ordering::Acquire)
            && self.permission.load(std::sync::atomic::Ordering::Acquire)
    }

    pub(super) fn finish_rebuild(&self) {
        self.restore_enabled
            .store(true, std::sync::atomic::Ordering::Relaxed);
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
        if !self.is_enabled()
            || !self
                .restore_enabled
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(persistence::Miss::Absent);
        }
        self.db.restore(key, uri, text, source_hash, context, store)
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
        if !self.is_enabled() {
            return (namespaces.iter().map(|ns| analyse(ns)).collect(), 0);
        }
        let source_hash = uri.to_file_path().and_then(|path| {
            let bytes = store.read(&path).ok()?;
            let (decoded, _) = tcl_lsp_core::source_decode::decode_source(&bytes);
            (tcl_lexer::normalise_lone_cr(&decoded) == text).then(|| persistence::digest(&bytes))
        });
        let Some(source_hash) = source_hash else {
            return (namespaces.iter().map(|ns| analyse(ns)).collect(), 0);
        };
        let mut entries = BTreeMap::new();
        let mut restored = 0;
        let views = namespaces
            .iter()
            .map(|ns| {
                let key = format!("view:{}\0{ns}", uri.as_str());
                let context = fingerprint(&(self.context.to_string(), dialect, ns));
                if let Ok(seed) =
                    self.restore(&key, uri.as_str(), text, source_hash, context, store)
                {
                    restored += 1;
                    return seed;
                }
                let seed = analyse(ns);
                if let Some(entry) = Entry::encode(&seed, text, source_hash, context, Vec::new()) {
                    entries.insert(key, entry);
                }
                seed
            })
            .collect();
        {
            let mut startup = self
                .startup
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(write) = startup.as_mut() {
                write.entries.extend(entries);
                write.views_restored += restored;
                write.views_analysed += namespaces.len() - restored;
                return (views, restored);
            }
        }
        if !entries.is_empty() {
            let cache = Arc::clone(self);
            crate::rt::spawn(async move {
                if let Ok(Err(error)) = crate::rt::spawn_blocking(move || {
                    cache
                        .db
                        .write_scan(entries, None, false, None, || cache.is_enabled())
                })
                .await
                {
                    eprintln!("index: could not write source-site views ({error})");
                }
            });
        }
        (views, restored)
    }
}

impl crate::Backend {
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
        persistence_inputs: Option<(Arc<std::sync::atomic::AtomicBool>, u128)>,
        rebuild: bool,
    ) -> Option<Arc<ScanCache>> {
        if let Some((permission, package_world)) = persistence_inputs {
            let mut dialects: Vec<_> = analysis
                .folder_dialects
                .iter()
                .map(|(uri, name)| (uri.as_str(), name.as_str()))
                .collect();
            dialects.sort_unstable();
            let paths = packs.files();
            let store = Arc::clone(&self.store);
            let pack_fingerprint = crate::rt::spawn_blocking(move || {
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
                    "defaultDialect": analysis.default_dialect,
                    "folderDialects": dialects,
                    "maxFiles": *self.workspace_scan_max_files.lock().await,
                    "inputs": format!("{:?}", analysis.resource),
                    "packKey": packs.key,
                    "packFingerprint": pack_fingerprint,
                    "packageWorld": package_world.to_string(),
                }),
                analysis.clone(),
                permission,
                rebuild,
            );
            let opened = crate::rt::timeout(Duration::from_secs(5), open)
                .await
                .map_err(|_| "timed out opening the workspace database".to_owned())
                .and_then(std::convert::identity);
            match opened {
                Ok(cache) => cache,
                Err(error) => {
                    self.client
                        .log_message(
                            crate::MessageType::LOG,
                            format!("index: workspace database unavailable ({error})"),
                        )
                        .await;
                    None
                }
            }
        } else {
            None
        }
    }

    pub(super) async fn commit_workspace_cache(&self, cache: &Arc<ScanCache>) {
        let Some(write) = cache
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
        let count = write.entries.len();
        let report = serde_json::json!({
            "restored": write.restored,
            "analysed": write.analysed,
            "viewsRestored": write.views_restored,
            "viewsAnalysed": write.views_analysed,
            "saved": count,
            "misses": write.misses.iter().map(|(reason, count)| (format!("{reason:?}"), count))
                .collect::<BTreeMap<_, _>>(),
        });
        let guard = Arc::clone(&self.workspace_cache_refresh.gate)
            .lock_owned()
            .await;
        let writer = Arc::clone(cache);
        let active = Arc::clone(&self.workspace_index_cache);
        let result = crate::rt::spawn_blocking(move || {
            let _guard = guard;
            let result = writer.db.write_scan(
                write.entries,
                Some(&write.inventory),
                writer.rebuild,
                Some((writer.context, &writer.context_description)),
                || writer.is_enabled(),
            );
            if matches!(result, Ok(true)) {
                writer.finish_rebuild();
                *writer
                    .report
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = report;
                // The commit can finish after its LSP request is cancelled.
                // Install the committed handle before releasing the write lane.
                let mut active = active.blocking_lock();
                if writer.is_enabled()
                    && let Some(previous) = active.replace(Arc::clone(&writer))
                {
                    previous.stop();
                }
            }
            result
        })
        .await;
        let message = match result {
            Ok(Ok(true)) => format!(
                "index: workspace restored={}, analysed={} (views restored={}, analysed={}, saved={count}, misses={:?})",
                write.restored,
                write.analysed,
                write.views_restored,
                write.views_analysed,
                write.misses,
            ),
            Ok(Ok(false)) => "index: workspace write superseded".to_owned(),
            Ok(Err(error)) => format!("index: workspace write failed ({error})"),
            Err(error) => format!("index: workspace write interrupted ({error})"),
        };
        self.client
            .log_message(crate::MessageType::LOG, message)
            .await;
        self.arm_workspace_cache_refresh().await;
    }

    pub(super) async fn schedule_workspace_cache_refresh<'a>(
        &self,
        uris: impl IntoIterator<Item = &'a crate::Uri>,
    ) {
        if self.index_write_permission().await.is_some() {
            self.workspace_cache_refresh.queue(uris);
            self.arm_workspace_cache_refresh().await;
        }
    }

    async fn cache_flush(&self) -> Option<CacheFlush> {
        let cache = self.workspace_index_cache.lock().await.clone()?;
        cache.is_enabled().then_some(())?;
        Some(CacheFlush {
            cache,
            store: Arc::clone(&self.store),
            overrides: self.document_dialect_override_snapshot().await,
            pending: Arc::clone(&self.workspace_cache_refresh.pending),
            gate: Arc::clone(&self.workspace_cache_refresh.gate),
        })
    }

    async fn arm_workspace_cache_refresh(&self) {
        if self
            .workspace_cache_refresh
            .pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_empty()
        {
            return;
        }
        let Some(flush) = self.cache_flush().await else {
            return;
        };
        let client = self.client.clone();
        let mut task = self.workspace_cache_refresh.task.lock().await;
        if let Some(previous) = task.take() {
            previous.abort();
        }
        *task = Some(crate::rt::spawn(async move {
            loop {
                crate::rt::sleep(Duration::from_secs(60)).await;
                match flush.run().await {
                    Ok(()) => break,
                    Err(error) => {
                        client
                            .log_message(
                                crate::MessageType::LOG,
                                format!("index: workspace idle write failed ({error})"),
                            )
                            .await;
                    }
                }
            }
        }));
    }

    pub(super) async fn flush_workspace_cache(&self) {
        self.edits_settled().await;
        let Some(flush) = self.cache_flush().await else {
            return;
        };
        // Some clients quit with buffers still open or omit save notifications.
        // Read their backing files through the same disk-only flush as saves.
        {
            let documents = self.documents.lock("flush_workspace_cache").await;
            self.workspace_cache_refresh.queue(documents.keys());
        }
        self.workspace_cache_refresh.cancel().await;
        if let Err(error) = flush.run().await {
            self.client
                .log_message(
                    crate::MessageType::LOG,
                    format!("index: workspace shutdown write failed ({error})"),
                )
                .await;
        }
    }

    pub(super) async fn drop_saved_indexes(&self) -> Result<usize, String> {
        self.wait_for_workspace_scan().await;
        let scan_guard = Arc::clone(&self.workspace_scan_gate).lock_owned().await;
        {
            let mut current = self.workspace_scan_persist_index.lock().await;
            if let Some(previous) = current.as_mut() {
                previous.store(false, std::sync::atomic::Ordering::Release);
                *previous = Arc::new(std::sync::atomic::AtomicBool::new(true));
            }
        }
        if let Some(cache) = self.workspace_index_cache.lock().await.take() {
            cache.stop();
        }
        self.workspace_cache_refresh.cancel().await;
        self.workspace_cache_refresh
            .pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        let report = crate::rt::spawn_blocking(move || {
            // The blocking task keeps its place even if the client cancels.
            let _scan_guard = scan_guard;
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
        expected: std::collections::HashMap<crate::Uri, Arc<str>>,
    ) -> (
        Vec<PathBuf>,
        Vec<crate::LibraryIndexFile>,
        std::collections::HashSet<crate::Uri>,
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
            },
            overrides: self.document_dialect_override_snapshot().await,
            permission: permission.clone(),
        };
        let store = Arc::clone(&self.store);
        let paths = files.clone();
        let scan = crate::rt::spawn_blocking(move || {
            scan_libraries(store.as_ref(), paths, &inputs, &expected)
        });
        let Ok(Ok(report)) = crate::rt::timeout(Duration::from_secs(5), scan).await else {
            return (files, Vec::new(), std::collections::HashSet::new());
        };
        for error in report.errors {
            self.client
                .log_message(
                    crate::MessageType::LOG,
                    format!("index: library database unavailable ({error})"),
                )
                .await;
        }
        if !report.writes.is_empty() {
            let Some(permission) = permission else {
                return (report.fallback, report.files, report.unchanged);
            };
            let client = self.client.clone();
            let restored = report.restored;
            let analysed = report.files.len() - restored;
            crate::rt::spawn(async move {
                let errors = crate::rt::spawn_blocking(move || {
                    report
                        .writes
                        .into_iter()
                        .filter(|write| !write.entries.is_empty())
                        .filter_map(|write| {
                            write
                                .db
                                .write_scan(write.entries, None, false, None, || {
                                    permission.load(std::sync::atomic::Ordering::Acquire)
                                })
                                .err()
                        })
                        .collect::<Vec<_>>()
                })
                .await
                .unwrap_or_default();
                if errors.is_empty() {
                    client
                        .log_message(
                            crate::MessageType::LOG,
                            format!("index: library restored={restored}, analysed={analysed}"),
                        )
                        .await;
                } else {
                    for error in errors {
                        client
                            .log_message(
                                crate::MessageType::LOG,
                                format!("index: library write failed ({error})"),
                            )
                            .await;
                    }
                }
            });
        }
        (report.fallback, report.files, report.unchanged)
    }
}
