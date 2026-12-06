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
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tcl_lsp_core::workspace_index::persistence::{
    self, DropGeneration, ExecutableCache, IndexCache, IndexReader,
};
use tcl_runtime_api::ExecutableArtifactStore;

type Pending = Box<dyn FnOnce() -> Option<Vec<u8>> + Send>;
const WARMUP_VERSION: u64 = 1;

pub(crate) struct WarmupCache {
    path: PathBuf,
    source: PathBuf,
    runtime_version: tcl_dialect::TclVersion,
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
        if persistence::disabled() {
            return None;
        }
        let source = PathBuf::from(format!("embedded/{}-autoload.tcl", profile.name));
        let path = IndexCache::artifact_path("vm.warmup", WARMUP_VERSION, &source)?;
        let generation = DropGeneration::capture_for(&path).ok()?;
        let epoch = IndexReader::open(&path)
            .ok()
            .and_then(|reader| reader.epoch().ok());
        let cache = ExecutableCache::new(path.clone(), profile.name.as_bytes());
        Some(Arc::new(Self {
            path,
            source,
            runtime_version: profile.vm_runtime_version,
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
        self.active.store(false, Ordering::Release);
        let pending = std::mem::take(
            &mut *self
                .pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        let used = self.used.load(Ordering::Acquire);
        let rebuild_ms = self.rebuild_ms.load(Ordering::Acquire);
        if pending.is_empty() && !used {
            return;
        }
        let path = self.path.clone();
        let source = self.source.clone();
        let cache = self.cache.clone();
        let version = self.runtime_version;
        let epoch = self.epoch;
        let generation = self.generation;
        let worker = std::thread::Builder::new().name("tclvm-warmup-cache".to_owned()).spawn(move || {
            if pending.is_empty() {
                if let Ok(reader) = IndexReader::open(&path) {
                    let _ = reader.record_use();
                }
                return;
            }
            let Ok(Some(_fence)) = generation.begin_write_for(&path) else { return };
            let mut producer = persistence::producer_information("tclvm", &tcl_version::BUILD_FIELDS);
            producer["source"] = serde_json::json!({
                "kind": "artifact", "namespace": "vm.warmup", "formatVersion": WARMUP_VERSION, "file": source,
            });
            let Ok((db, _)) = IndexCache::open_recovering_with_producer(&path, Some(&producer)) else { return };
            if epoch.is_some_and(|epoch| db.epoch() != epoch) {
                return;
            }
            let source_hash = persistence::digest(tcl_vm::Vm::autoload_source(version).as_bytes());
            for (key, encode) in pending {
                if let Some(payload) = encode().and_then(|payload| cache.seal(key, source_hash, payload)) {
                    let _ = db.try_write_artifact(cache.row_key(key), &payload, || true);
                }
            }
            drop(db);
            if let Ok(reader) = IndexReader::open(&path) {
                let _ = reader.record_activity(used, rebuild_ms);
            }
        });
        *self
            .worker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = worker.ok();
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
