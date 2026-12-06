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

//! The CLI's deterministic bootstrap compiles through the native artifact store.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tcl_cache::{
    self as persistence, ArtifactCache as IndexCache, ArtifactReader as IndexReader,
    DropGeneration, ExecutableCache,
};
use tcl_compiler::compile_service::FileArtifactStores;
use tcl_runtime_api::{ExecutableArtifactStore, FileCompileInput};

type Pending = Box<dyn FnOnce() -> Option<Vec<u8>> + Send>;
const WARMUP_VERSION: u64 = 1;
const MAX_SOURCED_SCRIPTS_PER_RUN: usize = 256;

pub(crate) struct WarmupCache {
    path: PathBuf,
    source: PathBuf,
    namespace: &'static str,
    dialect: &'static str,
    source_digest: u128,
    cache: ExecutableCache,
    epoch: Option<u64>,
    generation: DropGeneration,
    active: AtomicBool,
    used: AtomicBool,
    rebuild_ms: AtomicU64,
    pending: Mutex<BTreeMap<u128, Pending>>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl WarmupCache {
    pub(crate) fn open(profile: &tcl_dialect::DialectProfile) -> Option<Arc<Self>> {
        let source = PathBuf::from(format!("embedded/{}-autoload.tcl", profile.name));
        let digest =
            persistence::digest(tcl_vm::Vm::autoload_source(profile.vm_runtime_version).as_bytes());
        Self::open_source(profile, source.clone(), &source, "vm.warmup", digest)
    }

    fn open_source(
        profile: &tcl_dialect::DialectProfile,
        source: PathBuf,
        identity: &Path,
        namespace: &'static str,
        source_digest: u128,
    ) -> Option<Arc<Self>> {
        if persistence::disabled() {
            return None;
        }
        let path = IndexCache::artifact_path(namespace, WARMUP_VERSION, identity)?;
        let generation = DropGeneration::capture_for(&path).ok()?;
        let epoch = IndexReader::open(&path)
            .ok()
            .and_then(|reader| reader.epoch().ok());
        let mut scope = profile.name.as_bytes().to_vec();
        scope.extend_from_slice(&source_digest.to_le_bytes());
        let cache = ExecutableCache::new(path.clone(), &scope);
        Some(Arc::new(Self {
            path,
            source,
            namespace,
            dialect: profile.name,
            source_digest,
            cache,
            epoch,
            generation,
            active: true.into(),
            used: false.into(),
            rebuild_ms: 0.into(),
            pending: Mutex::default(),
            worker: Mutex::default(),
        }))
    }

    pub(crate) fn finish(&self) {
        let Some(write) = self.take_write() else {
            return;
        };
        let worker = std::thread::Builder::new()
            .name("tclvm-warmup-cache".to_owned())
            .spawn(write);
        *self
            .worker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = worker.ok();
    }

    fn take_write(&self) -> Option<impl FnOnce() + Send + use<>> {
        if !self.active.swap(false, Ordering::AcqRel) {
            return None;
        }
        let pending = std::mem::take(
            &mut *self
                .pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        let used = self.used.load(Ordering::Acquire);
        let rebuild_ms = self.rebuild_ms.load(Ordering::Acquire);
        if pending.is_empty() && !used {
            return None;
        }
        let path = self.path.clone();
        let source = self.source.clone();
        let cache = self.cache.clone();
        let namespace = self.namespace;
        let dialect = self.dialect;
        let source_hash = self.source_digest;
        let epoch = self.epoch;
        let generation = self.generation;
        Some(move || {
            if pending.is_empty() {
                if let Ok(reader) = IndexReader::open(&path) {
                    let _ = reader.record_use();
                }
                return;
            }
            let Ok(Some(_fence)) = generation.begin_write_for(&path) else {
                return;
            };
            let mut producer =
                persistence::producer_information("tclvm", &tcl_version::BUILD_FIELDS);
            producer["source"] = serde_json::json!({
                "kind": "artifact", "namespace": namespace, "formatVersion": WARMUP_VERSION,
                "file": source, "dialect": dialect,
            });
            let Ok((db, _)) = IndexCache::open_recovering_with_producer(&path, Some(&producer))
            else {
                return;
            };
            if epoch.is_some_and(|epoch| db.epoch() != epoch) {
                return;
            }
            for (key, encode) in pending {
                if let Some(payload) =
                    encode().and_then(|payload| cache.seal(key, source_hash, payload))
                {
                    let _ = db.try_write_artifact(cache.row_key(key), &payload, || true);
                }
            }
            drop(db);
            if let Ok(reader) = IndexReader::open(&path) {
                let _ = reader.record_activity(used, rebuild_ms);
            }
        })
    }
}

impl ExecutableArtifactStore for WarmupCache {
    fn enabled(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    fn restore(&self, key: u128) -> Option<Vec<u8>> {
        let bytes = self.cache.restore(key)?;
        self.used.store(true, Ordering::Release);
        Some(bytes)
    }

    fn queue(&self, key: u128, rebuild_ms: u64, encode: Pending) {
        self.rebuild_ms.fetch_add(rebuild_ms, Ordering::Relaxed);
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, encode);
    }
}

impl Drop for WarmupCache {
    fn drop(&mut self) {
        if let Some(worker) = self
            .worker
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            let _ = worker.join();
        }
    }
}

/// Admit only actual source reads from the standard library selected at VM creation.
pub(crate) fn library_stores(vm: &tcl_vm::Vm) -> Option<FileArtifactStores> {
    let root = vm.get_var("::tcl_library")?;
    let library = std::fs::canonicalize(root.to_str().as_ref()).ok()?;
    if !library.is_dir() {
        return None;
    }
    let stores = LibraryStores {
        library,
        caches: Mutex::default(),
    };
    Some(Arc::new(move |file, profile| {
        stores.for_file(file, profile)
    }))
}

type LibraryKey = (PathBuf, &'static str, u128);

struct LibraryStores {
    library: PathBuf,
    caches: Mutex<BTreeMap<LibraryKey, Arc<WarmupCache>>>,
}

impl LibraryStores {
    fn for_file(
        &self,
        file: FileCompileInput<'_>,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Option<Arc<dyn ExecutableArtifactStore>> {
        let path = Path::new(file.path);
        // Autoload records use absolute paths. Relative paths can be framed by
        // a host-specific working directory that is not this process's cwd.
        if !path.is_absolute() {
            return None;
        }
        let source = std::fs::canonicalize(path).ok()?;
        if !source.starts_with(&self.library) || !source.is_file() {
            return None;
        }
        let digest = persistence::digest(file.bytes);
        let key = (source.clone(), profile.name, digest);
        let mut caches = self
            .caches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(cache) = caches.get(&key) {
            return Some(Arc::clone(cache) as Arc<dyn ExecutableArtifactStore>);
        }
        if caches.len() >= MAX_SOURCED_SCRIPTS_PER_RUN {
            return None;
        }
        let mut identity = source.as_os_str().to_os_string();
        identity.push(format!(".{}", profile.name));
        let cache =
            WarmupCache::open_source(profile, source, Path::new(&identity), "vm.library", digest)?;
        caches.insert(key, Arc::clone(&cache));
        Some(cache)
    }
}

impl Drop for LibraryStores {
    fn drop(&mut self) {
        let caches = self
            .caches
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for cache in caches.values() {
            if let Some(write) = cache.take_write() {
                write();
            }
        }
    }
}
