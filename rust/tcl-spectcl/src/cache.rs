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

//! The compiled-pack cache — the **one door** production code loads a
//! `.tclspec` through ([`evaluate_pack_cached`]).
//!
//! `docs/design/registry/spec-packs.md`: on first load a pack's compiled form is
//! written to `$XDG_CACHE_HOME/tcl-lsp/spectcl/` (and the platform
//! equivalents) keyed by an **xxhash-class** digest of the pack source *plus
//! the `SpecTcl` vocabulary version, the loader build, the provenance tier
//! and the workspace trust state*, so an edited pack or an upgraded server
//! recompiles exactly once and everything else is a hash check and a fast
//! read.
//!
//! ## Disposable by contract
//!
//! This is the property the whole module is built around, and it is a
//! *contract*, not an implementation detail: **delete the cache and nothing
//! breaks but first-load time.** Every failure path — a missing directory, an
//! unreadable file, a truncated write, a format from a future server, a
//! garbage byte in the middle — falls back to a fresh parse and, where it can,
//! rewrites the entry. No cache condition is ever surfaced to the user as an
//! error, because none of them is one. `cargo test` exercises exactly that:
//! [`tests::a_corrupt_entry_falls_back_to_a_fresh_parse`] truncates, transposes
//! and re-keys entries and asserts the load is byte-identical every time.
//!
//! ## What is cached
//!
//! Both the legacy segmentation cache and the shared native artifact cache
//! use the inputs of [`crate::loader::EvalSnapshotKey`] —
//! content hash × vocabulary version × loader-eval version × provenance tier
//! × workspace trust — stamped with this build ([`stamp_build`]); there is
//! no second cache identity anywhere in the crate.
//!
//! - **In memory**: the finished [`Pack`]. It cannot go to disk at all — a
//!   resolved `CommandSpec` holds function pointers into this binary — so this
//!   tier lives and dies with the process. A pack that used `available?` is
//!   target-dependent (design E-R1) and is never stored.
//! - **On disk**: the **segmented statement tree** the evaluation loader
//!   parses on its way in, which is what makes the *next process* cheap. It is
//!   the only part of loading that a new process can be spared, and
//!   `docs/design/registry/spec-packs.md` measures it at 4.28 ms for a 2,000-line pack.
//! - **Shared native artifacts**: evaluated registrations are replayed through
//!   the live vocabulary. The native LSP supplies a read-only index and saves
//!   pending snapshots on its idle writer. Packs with includes or dependent on
//!   `available?` use ordinary evaluation.
//!
//! The in-memory tier is unbounded and never evicted, which is the right
//! trade here rather than an oversight: a `Pack` is built out of `&'static`
//! data leaked once at load ([`crate::loader`]'s "`&'static` by leaking"),
//! so re-loading an edited pack leaks a *fresh* set either way. Serving the
//! memo is therefore strictly less allocation than re-evaluating; the
//! underlying leak is a registry-generations gap (redesign §11.2 D10).
//!
//! Hook bytecode is not stored in either tier. The loader carries hook
//! bodies as text; [`crate::hooks`] assigns their registry slots and publishes
//! the host plan. Each worker compiles the bodies into its own sandboxed
//! engine when it installs that plan. A hook abstains on a worker without a
//! host, or when its slot is unavailable or quarantined.
//!
//! ## How it hooks into the loader
//!
//! [`crate::loader::statements`] is a pure function of `(source, base_line,
//! bom)` and is the single door every level of a pack reaches the CST
//! through — the evaluation loader's verbatim index, its static fast path,
//! and every nested block a replayed row reads. So the on-disk tier is a
//! **memo on that one function**, installed for the duration of one
//! [`evaluate_pack_cached`] call. The loader neither knows nor can tell: with
//! no memo installed it parses exactly as before, which is why
//! [`crate::loader::evaluate_pack`] stays the plain, cache-free entry point
//! for a caller that wants no cache at all.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};

use rustc_hash::FxHashMap;
use xxhash_rust::xxh3::Xxh3;

use tcl_dialect::model::WorkspaceTrust;
pub use tcl_runtime_api::ExecutableArtifactStore;

use crate::VOCABULARY_VERSION;
use crate::discovery::Tier;
#[cfg(not(target_family = "wasm"))]
pub use crate::loader::EvaluatedSnapshot;
use crate::loader::{
    EvalOptions, EvalSnapshotKey, FileBom, IncludeContext, LOADER_EVAL_VERSION, Pack, Stmt, Word,
    eval_snapshot_key,
};
#[cfg(not(target_family = "wasm"))]
use tcl_cache::{ArtifactReader as IndexReader, DropGeneration, ExecutableCache};

/// Version of the persisted evaluated-registration structure.
#[cfg(not(target_family = "wasm"))]
pub const EVALUATED_FORMAT_VERSION: u64 = 2;

/// Namespace of the evaluated registration cache.
#[cfg(not(target_family = "wasm"))]
/// Cache namespace for evaluated `SpecTcl` source files.
pub const EVALUATED_NAMESPACE: &str = "spectcl.evaluated";

/// The reusable results of one pack load, to be written when idle.
#[cfg(not(target_family = "wasm"))]
#[derive(Default)]
pub struct EvaluatedCacheReport {
    /// Valid saved registrations replayed in this load.
    pub restored: usize,
    /// Databases whose validated records were used, for coalesced idle touch.
    pub used: Vec<PathBuf>,
    /// Fresh evaluations ready to encode and save.
    pub pending: Vec<EvaluatedArtifact>,
}

/// One evaluation and the database generation it was built against.
#[cfg(not(target_family = "wasm"))]
pub struct EvaluatedArtifact {
    /// Path of the `SpecTcl` source.
    pub source: PathBuf,
    /// Path of its cache database.
    pub database: PathBuf,
    /// Clear epoch before evaluation, when a database already existed.
    pub epoch: Option<u64>,
    /// Cache-wide clear generation captured before evaluation.
    pub generation: DropGeneration,
    /// Name declared by `speclib`.
    pub pack_name: String,
    /// `SpecTcl` vocabulary version declared by `speclib`.
    pub vocabulary_version: String,
    /// The replayable registrations and the scope for sealing them.
    pub record: EvaluatedRecord,
    /// Cost of computing the registrations on the cold path.
    pub rebuild_ms: u64,
}

/// A pending registration snapshot bound to its source and trust scope.
#[cfg(not(target_family = "wasm"))]
pub struct EvaluatedRecord {
    cache: ExecutableCache,
    key: u128,
    snapshot: EvaluatedSnapshot,
    source_digest: u128,
}

#[cfg(not(target_family = "wasm"))]
impl EvaluatedRecord {
    /// The key of the authenticated artifact row.
    #[must_use]
    pub fn row_key(&self) -> u128 {
        self.cache.row_key(self.key)
    }

    /// Authenticate registration data, which can include executable hook bodies.
    #[must_use]
    pub fn seal(&self) -> Option<Vec<u8>> {
        self.cache
            .seal_evaluation(self.key, self.source_digest, self.snapshot.encode()?)
    }
}

/// Show authenticated registrations as saved, without replaying hooks.
/// Callers must authenticate the artifact envelope before decoding.
#[cfg(not(target_family = "wasm"))]
#[must_use]
pub fn inspect_evaluated(bytes: &[u8]) -> Option<EvaluatedSnapshot> {
    postcard::from_bytes(bytes).ok()
}

#[cfg(not(target_family = "wasm"))]
struct EvaluatedCache {
    database_for: fn(&Path) -> Option<PathBuf>,
    force: bool,
    report: EvaluatedCacheReport,
}

/// The source and runtime scope a pack's executable cache is bound to.
pub struct ExecutableSource<'a> {
    /// Original package source or a synthetic embedded path.
    pub path: &'a Path,
    /// Declared pack name when available.
    pub name: &'a str,
    /// `SpecTcl` vocabulary version.
    pub vocabulary: &'a str,
    /// Sandbox capabilities or hook plan identity.
    pub scope: &'a str,
    /// Digest of the source or merge inputs actually evaluated by the loader.
    pub source_digest: u128,
    /// All original files for a merged pack. Empty for single-file scopes.
    pub merged_inputs: &'a [(PathBuf, u128)],
}

/// Digest the paths and bytes that produced a merged hook plan, in merge order.
#[must_use]
pub fn merged_source_digest<'a>(inputs: impl IntoIterator<Item = (&'a Path, u128)>) -> u128 {
    let mut stamp = xxhash_rust::xxh3::Xxh3::new();
    stamp.update(b"SpecTcl merged source proof v1");
    for (path, hash) in inputs {
        let bytes = path.as_os_str().as_encoded_bytes();
        stamp.update(&(bytes.len() as u64).to_le_bytes());
        stamp.update(bytes);
        stamp.update(&hash.to_le_bytes());
    }
    stamp.digest128()
}

/// Resolve the executable artifact scope of a `SpecTcl` source.
pub type ExecutableSources =
    Arc<dyn Fn(ExecutableSource<'_>) -> Option<Arc<dyn ExecutableArtifactStore>> + Send + Sync>;

pub(crate) fn executable_source_digest(source: &str) -> Option<u128> {
    #[cfg(not(target_family = "wasm"))]
    if EXECUTABLE_SOURCES.with(|slot| slot.borrow().is_some()) {
        return Some(xxhash_rust::xxh3::xxh3_128(source.as_bytes()));
    }
    let _ = source;
    None
}

#[cfg(not(target_family = "wasm"))]
thread_local! {
    static EVALUATED: RefCell<Option<EvaluatedCache>> = const { RefCell::new(None) };
    static EXECUTABLE_SOURCES: RefCell<Option<ExecutableSources>> = const { RefCell::new(None) };
}

/// Attach the application's executable cache to this pack-loading pass.
#[cfg(not(target_family = "wasm"))]
pub fn with_executable_sources<T>(sources: ExecutableSources, load: impl FnOnce() -> T) -> T {
    struct Reset(Option<ExecutableSources>);
    impl Drop for Reset {
        fn drop(&mut self) {
            EXECUTABLE_SOURCES.with(|slot| slot.replace(self.0.take()));
        }
    }
    let _reset = Reset(EXECUTABLE_SOURCES.with(|slot| slot.replace(Some(sources))));
    load()
}

/// Load packs with the persistent evaluated-registration cache attached.
#[cfg(not(target_family = "wasm"))]
pub fn with_evaluated_cache<T>(
    database_for: fn(&Path) -> Option<PathBuf>,
    force: bool,
    load: impl FnOnce() -> T,
) -> (T, EvaluatedCacheReport) {
    struct Reset(Option<EvaluatedCache>);
    impl Drop for Reset {
        fn drop(&mut self) {
            EVALUATED.with(|cache| cache.replace(self.0.take()));
        }
    }
    let guard = Reset(EVALUATED.with(|cache| {
        cache.replace(Some(EvaluatedCache {
            database_for,
            force,
            report: EvaluatedCacheReport::default(),
        }))
    }));
    let loaded = load();
    let report = EVALUATED
        .with(RefCell::take)
        .map_or_else(EvaluatedCacheReport::default, |cache| cache.report);
    drop(guard);
    (loaded, report)
}

#[cfg(not(target_family = "wasm"))]
fn evaluated_key(root: u64, tier: Tier, trust: WorkspaceTrust) -> u128 {
    let mut stamp = Xxh3::new();
    stamp_build(&mut stamp);
    stamp.update(&EVALUATED_FORMAT_VERSION.to_le_bytes());
    stamp.update(&root.to_le_bytes());
    stamp.update(&[tier as u8, tier.trust_under(trust) as u8]);
    stamp.digest128()
}

/// Set to `1` to bypass the on-disk cache entirely (still correct, just
/// slower). For bisecting a suspected cache bug without deleting a user's
/// directory.
pub const DISABLE_ENV: &str = "TCL_LSP_SPEC_CACHE_DISABLE";

/// Override for the cache directory, for an operator who wants the cache
/// somewhere other than the platform default.
pub const DIR_ENV: &str = "TCL_LSP_SPEC_CACHE_DIR";

/// In-process override of [`dir`] and the disable switch, set by
/// [`redirect_for_test`].
///
/// The env vars above are read *by* the server and cannot be set *from* it:
/// `std::env::set_var` is `unsafe` on edition 2024 and this workspace forbids
/// `unsafe`. So the test seam is a plain mutex rather than an environment
/// mutation — which is the better seam anyway, since it is scoped to the
/// process rather than inherited by every child it spawns.
#[cfg(not(test))]
mod redirect {
    use std::path::PathBuf;

    static OVERRIDE: std::sync::Mutex<Option<(PathBuf, bool)>> = std::sync::Mutex::new(None);

    pub(super) fn set(target: Option<(PathBuf, bool)>) {
        if let Ok(mut guard) = OVERRIDE.lock() {
            *guard = target;
        }
    }

    pub(super) fn read<T>(read: impl Fn(&(PathBuf, bool)) -> T) -> Option<T> {
        OVERRIDE.lock().ok()?.as_ref().map(read)
    }
}

/// In this crate's unit tests the override belongs to the thread that set it.
/// A test on another thread then keeps the default-off cache of [`disabled`],
/// so a load that misses [`REDIRECT_LOCK`] cannot write into the directory a
/// redirected test is counting.
#[cfg(test)]
mod redirect {
    use std::cell::RefCell;
    use std::path::PathBuf;

    thread_local! {
        static OVERRIDE: RefCell<Option<(PathBuf, bool)>> = const { RefCell::new(None) };
    }

    pub(super) fn set(target: Option<(PathBuf, bool)>) {
        OVERRIDE.with_borrow_mut(|slot| *slot = target);
    }

    pub(super) fn read<T>(read: impl Fn(&(PathBuf, bool)) -> T) -> Option<T> {
        OVERRIDE.with_borrow(|slot| slot.as_ref().map(read))
    }
}

/// Serialises every test that touches the process-global cache directory —
/// the ones in this module that *swap* it, and the ones elsewhere in the crate
/// that merely load a pack through it. Both have to be held apart: a load
/// writes a cache entry, and a redirected test counts the entries it wrote.
#[cfg(test)]
pub(crate) static REDIRECT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Hold [`REDIRECT_LOCK`] for a test that loads a pack, reads a bundled
/// pack set or builds a registry from one.
#[cfg(test)]
pub(crate) fn cache_guard() -> std::sync::MutexGuard<'static, ()> {
    REDIRECT_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Point the cache at `dir` (and optionally switch it off) for the rest of the
/// process, or pass [`None`] to restore the configured behaviour.
///
/// Public because the LSP server's end-to-end tests need a cache that is
/// private to the test run; production configuration goes through [`DIR_ENV`].
pub fn redirect_for_test(target: Option<(PathBuf, bool)>) {
    redirect::set(target);
}

fn override_of<T>(read: impl Fn(&(PathBuf, bool)) -> T) -> Option<T> {
    redirect::read(read)
}

/// The on-disk format version. Bumped when the byte layout below changes; an
/// entry written by any other version is simply not read.
///
/// Bumped to 2 when the memo key gained its BOM-disposition byte:
/// a version-1 entry's per-entry records are one byte shorter, so
/// reading one as version 2 would misalign every field after the first. The
/// cache is disposable by contract, so an unread entry costs one reparse.
const FORMAT: u8 = 2;

/// File magic, so a stray file in the directory is never mistaken for an entry.
const MAGIC: &[u8; 7] = b"TCLSPKC";

// The key

/// Mix the vocabulary version, crate version, loader build and format version
/// into `hasher` — everything about *this server* that changes what a pack
/// source means.
///
/// The loader-build word is [`LOADER_EVAL_VERSION`], the same constant
/// [`EvalSnapshotKey`] carries: there is one loader, so there is one word for
/// "which build of it answered". Bump it whenever a change to the loader
/// alters what a given `.tclspec` source produces in a release where the crate
/// version does not move (during development, that is every time). The
/// workspace version is in the stamp too, so a shipped upgrade already
/// invalidates; the constant is what keeps a working tree honest between
/// releases.
///
/// Shared with [`crate::pack`]'s pack-set key so the two cannot disagree about
/// what constitutes "the same build".
pub(crate) fn stamp_build(hasher: &mut Xxh3) {
    hasher.update(MAGIC);
    hasher.update(&[FORMAT]);
    hasher.update(VOCABULARY_VERSION.as_bytes());
    hasher.update(&[0]);
    hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
    hasher.update(&[0]);
    hasher.update(&LOADER_EVAL_VERSION.to_le_bytes());
}

/// The on-disk entry key for one snapshot identity: the build stamp plus the
/// three fields of [`EvalSnapshotKey`] the stamp does not already carry.
///
/// The vocabulary and loader-eval versions are in the stamp rather than added
/// again here, so no field of the identity is counted twice and the two tiers
/// key off exactly the same facts. The trust byte is mixed for every tier,
/// trusted included, so adding it moved every entry key once: the cache
/// rebuilt on the first load after the change, which the disposable contract
/// makes invisible — no [`FORMAT`] bump, since no entry's layout changed.
fn entry_key(key: &EvalSnapshotKey) -> u64 {
    let mut hasher = Xxh3::new();
    stamp_build(&mut hasher);
    hasher.update(&key.content_hash.to_le_bytes());
    hasher.update(&[key.tier as u8]);
    hasher.update(&[key.trust as u8]);
    hasher.digest()
}

/// The cache key for one pack source at one provenance tier, under one
/// workspace trust state.
#[must_use]
pub fn key_for(source: &str, tier: Tier, trust: WorkspaceTrust) -> u64 {
    entry_key(&eval_snapshot_key(source, &options_for(tier, trust)))
}

/// The evaluation options a cached load runs under: the caller's tier and
/// trust state and the default budget. The cache always uses that budget, so
/// it is not another caller-selected axis of the identity.
fn options_for(tier: Tier, trust: WorkspaceTrust) -> EvalOptions {
    EvalOptions {
        tier,
        trust,
        ..EvalOptions::default()
    }
}

/// The compiled-pack cache directory: [`DIR_ENV`] when set, else
/// `<OS cache dir>/spectcl`.
#[must_use]
pub fn dir() -> PathBuf {
    if let Some(dir) = override_of(|(dir, _)| dir.clone()) {
        return dir;
    }
    if let Some(dir) = std::env::var_os(DIR_ENV)
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    tcl_userdirs::cache_dir().join("spectcl")
}

/// The entry path for `key`, fanned out one level so a workspace with many
/// packs does not build a single flat directory of thousands of files.
fn entry_path(key: u64) -> PathBuf {
    let hex = format!("{key:016x}");
    dir().join(&hex[..2]).join(format!("{hex}.pack"))
}

/// Whether the disk tier is off.
///
/// A unit test of this crate that has not redirected the cache writes nothing:
/// it owns no directory, and the developer's cache is not its to fill (#2302,
/// #2547). A test that exercises the disk tier redirects it to a directory it
/// removes.
fn disabled() -> bool {
    override_of(|(_, off)| *off).unwrap_or(cfg!(test))
        || std::env::var_os(DISABLE_ENV).is_some_and(|v| v == "1")
}

// The public entry point

/// The in-memory snapshot tier: one finished [`Pack`] per snapshot identity.
///
/// A `CommandSpec` holds function pointers into this binary, so a resolved
/// pack cannot be written to disk at all — this tier is what makes a *second
/// load in the same process* free, and the on-disk tier is what makes a second
/// *process* cheap. Target-dependent packs (design E-R1) are never stored.
static SNAPSHOT: LazyLock<Mutex<HashMap<EvalSnapshotKey, Pack>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn snapshot_get(key: &EvalSnapshotKey) -> Option<Pack> {
    SNAPSHOT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(key)
        .cloned()
}

fn snapshot_put(key: EvalSnapshotKey, pack: &Pack) {
    SNAPSHOT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, pack.clone());
}

/// Drop every in-memory snapshot. [`clear`] does this as part of clearing the
/// whole cache; the tests that must exercise the on-disk tier call it directly
/// so a memo hit cannot answer for the read they are checking.
pub(crate) fn forget_snapshots() {
    SNAPSHOT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

/// Whether one source's snapshot is currently held in memory — the observable
/// face of the E-R1 cacheability downgrade, for tests.
#[must_use]
pub fn snapshot_memoised(source: &str, tier: Tier, trust: WorkspaceTrust) -> bool {
    SNAPSHOT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains_key(&eval_snapshot_key(source, &options_for(tier, trust)))
}

/// Load a pack source through both cache tiers.
///
/// Semantically identical to [`crate::loader::evaluate_pack_with`] — same
/// [`Pack`], same notices, same order — for every input, every cache state,
/// and every I/O failure. The only observable difference is how long it takes.
///
/// This is the **one door** production code loads a pack through
/// ([`crate::pack`]'s discovery/merge, and so the LSP's startup and reload
/// path). A caller that wants no cache calls
/// [`crate::loader::evaluate_pack_with`] directly.
#[must_use]
pub fn evaluate_pack_cached(source: &str, tier: Tier, trust: WorkspaceTrust) -> Pack {
    let options = options_for(tier, trust);
    if disabled() {
        return crate::loader::evaluate_pack_with(source, &options);
    }
    let key = eval_snapshot_key(source, &options);
    if let Some(hit) = snapshot_get(&key) {
        return hit;
    }
    let pack = through_disk(&key, || crate::loader::evaluate_pack_with(source, &options));
    if !pack.target_dependent {
        snapshot_put(key, &pack);
    }
    pack
}

pub(crate) fn evaluate_pack_file(
    source: &str,
    tier: Tier,
    trust: WorkspaceTrust,
    path: &Path,
) -> Pack {
    #[cfg(not(target_family = "wasm"))]
    if !disabled() {
        let options = options_for(tier, trust);
        if let Some(pack) = evaluate_with_snapshot(source, &options, path) {
            return pack;
        }
    }
    if crate::loader::uses_include(source) {
        return evaluate_including_file(source, tier, trust, path);
    }
    evaluate_pack_cached(source, tier, trust)
}

fn evaluate_including_file(source: &str, tier: Tier, trust: WorkspaceTrust, path: &Path) -> Pack {
    let Some(directory) = path.parent().map(Path::to_path_buf) else {
        return evaluate_pack_including(
            source,
            tier,
            trust,
            &Rc::new(IncludeContext::for_file(path)),
        );
    };
    let inputs = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&inputs);
    let include = Rc::new(IncludeContext::new(move |name| {
        let path = directory.join(name);
        let source = std::fs::read_to_string(&path).map_err(|error| error.to_string());
        let digest = source
            .as_ref()
            .ok()
            .map(|text| xxhash_rust::xxh3::xxh3_128(text.as_bytes()));
        recorded.borrow_mut().push((path, digest));
        source
    }));
    let mut pack = evaluate_pack_including(source, tier, trust, &include);
    pack.file_includes = std::mem::take(&mut *inputs.borrow_mut());
    pack
}

#[cfg(not(target_family = "wasm"))]
fn evaluate_with_snapshot(source: &str, options: &EvalOptions, path: &Path) -> Option<Pack> {
    let (force, database_for) = EVALUATED.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|cache| (cache.force, cache.database_for))
    })?;
    let key = eval_snapshot_key(source, options);
    let database = database_for(path)?;
    let generation = DropGeneration::capture_for(&database).ok()?;
    let reader = IndexReader::open(&database).ok();
    let epoch = reader.as_ref().and_then(|db| db.epoch().ok());
    let artifact = evaluated_key(key.content_hash, key.tier, key.trust);
    let envelope = ExecutableCache::new(database.clone(), EVALUATED_NAMESPACE.as_bytes());
    let bytes = if force {
        None
    } else {
        reader
            .as_ref()
            .and_then(|db| envelope.restore_from(db, artifact))
    };
    if let Some(bytes) = bytes.as_deref() {
        if let Some(hit) = snapshot_get(&key).filter(|pack| pack.load_error.is_none()) {
            note_evaluated_hit(database, false);
            return Some(hit);
        }
        if let Some(snapshot) = inspect_evaluated(bytes) {
            let pack = snapshot.load(key.content_hash, options);
            note_evaluated_hit(database, true);
            snapshot_put(key, &pack);
            return Some(pack);
        }
    }
    let executable = EXECUTABLE_SOURCES.with(|slot| {
        let provider = slot.borrow().clone()?;
        provider(ExecutableSource {
            path,
            name: path
                .file_stem()
                .and_then(std::ffi::OsStr::to_str)
                .unwrap_or_default(),
            vocabulary: VOCABULARY_VERSION,
            scope: &format!("pack program/{key:?}/budget={:?}", options.config.budget),
            source_digest: xxhash_rust::xxh3::xxh3_128(source.as_bytes()),
            merged_inputs: &[],
        })
    });
    tcl_spec_hooks::with_executable_cache(executable, || {
        // Only the cold path needs to check whether the original source includes files.
        if crate::loader::uses_include(source) {
            return Some(evaluate_including_file(
                source,
                options.tier,
                options.trust,
                path,
            ));
        }
        let entry = entry_key(&key);
        let memo = read_entry(&entry_path(entry), entry).unwrap_or_default();
        let started = std::time::Instant::now();
        let ((pack, snapshot), _) =
            with_memo(memo, || crate::loader::evaluate_for_cache(source, options));
        if let Some(snapshot) = snapshot {
            EVALUATED.with(|cache| {
                if let Some(cache) = cache.borrow_mut().as_mut()
                    && cache.report.pending.len() < 64
                {
                    cache.report.pending.push(EvaluatedArtifact {
                        source: path.to_path_buf(),
                        database,
                        epoch,
                        generation,
                        pack_name: pack.name.clone(),
                        vocabulary_version: pack.dsl_version.clone(),
                        record: EvaluatedRecord {
                            cache: envelope,
                            key: artifact,
                            snapshot,
                            source_digest: tcl_cache::digest(source.as_bytes()),
                        },
                        rebuild_ms: u64::try_from(started.elapsed().as_millis())
                            .unwrap_or(u64::MAX)
                            .max(1),
                    });
                }
            });
        }
        if !pack.target_dependent {
            snapshot_put(key, &pack);
        }
        Some(pack)
    })
}

#[cfg(not(target_family = "wasm"))]
fn note_evaluated_hit(database: PathBuf, replayed: bool) {
    EVALUATED.with(|cache| {
        if let Some(cache) = cache.borrow_mut().as_mut() {
            cache.report.restored += usize::from(replayed);
            cache.report.used.push(database);
        }
    });
}

/// [`evaluate_pack_cached`] for a pack carrying `include` rows: the on-disk
/// tier is skipped (its key hashes only *this* file's bytes and so cannot see
/// an included file change under it), and so is the in-memory tier, for the
/// same reason.
///
/// Not a second loader and not a second cache — the same door with the tier
/// that cannot describe this input switched off, which is exactly what
/// [`DISABLE_ENV`] does for a whole process.
#[must_use]
pub fn evaluate_pack_including(
    source: &str,
    tier: Tier,
    trust: WorkspaceTrust,
    include: &Rc<IncludeContext>,
) -> Pack {
    crate::loader::evaluate_pack_in(source, &options_for(tier, trust), Some(Rc::clone(include)))
}

/// Run `load` with this identity's on-disk entry seeded as the segmentation
/// memo, writing the entry back when the load parsed something new.
fn through_disk(key: &EvalSnapshotKey, load: impl FnOnce() -> Pack) -> Pack {
    let entry = entry_key(key);
    let path = entry_path(entry);
    let seeded = read_entry(&path, entry).unwrap_or_default();
    let had_entry = !seeded.is_empty();

    let (pack, memo) = with_memo(seeded, load);

    // Rewrite when the load parsed something the entry did not have: a cold
    // cache, an entry from a loader that visited fewer blocks, or a partial
    // read. An unchanged entry is left alone so a read-only cache directory
    // (or a read-only filesystem) costs nothing after the first miss.
    if !had_entry || memo.parsed_something_new {
        write_entry(&path, entry, &memo);
    }
    pack
}

/// Delete the whole cache directory. Nothing depends on it existing, so this
/// is always safe; it exists for `tcl spec` maintenance verbs and for tests.
pub fn clear() -> std::io::Result<()> {
    forget_snapshots();
    match std::fs::remove_dir_all(dir()) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

// The memo — one segmentation table, live for one load

/// A memoised segmentation table.
///
/// Keyed by `(base_line, BOM disposition, byte length, xxh3 of the text)`. The
/// length is in the key alongside the digest because a memo hit returns
/// statements *without* re-comparing the text: two different sources colliding
/// would be a silent wrong parse, so the key carries a second, independent
/// discriminator.
///
/// The BOM disposition is in the key because it changes the answer, not just
/// the input: the same bytes segment differently as a file (a leading U+FEFF is
/// a prologue) and as a nested block (it is data), so a key without it would
/// describe two different results identically.
///
/// The memo is **load-bearing within one load** as well as across processes:
/// the evaluation loader segments the same text more than once on purpose —
/// the verbatim index walks the file's declarative skeleton, and the static
/// fast path re-segments each body it is handed — so the second and later
/// asks for a given `(text, base_line)` are memo hits even on a cold cache.
///
/// The BOM half of the key is **defensive rather than load-bearing**, which is
/// worth saying plainly so nobody trims it believing it is covered. A memo is
/// installed per *file* — [`evaluate_pack_cached`] wraps one load and seeds it
/// from that file's own entry — so two files never share one. Within a single
/// file the two dispositions cannot meet either: the file entry is keyed on
/// the whole source, and every block's text is strictly inside it, so the two
/// can never be equal. The key is still right, because one that omits
/// something affecting the answer is a silent wrong parse waiting for the
/// first caller that shares a memo more widely — but no test can reach it
/// today, and none pretends to.
#[derive(Debug, Default)]
struct Memo {
    entries: FxHashMap<MemoKey, Vec<Stmt>>,
    /// Insertion order, so a written entry replays in the order the loader
    /// asked for it — a rewrite of an unchanged pack is then byte-identical.
    order: Vec<MemoKey>,
    /// Whether anything was segmented for real during this load.
    parsed_something_new: bool,
}

impl Memo {
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

thread_local! {
    /// The memo for the load running on this thread, if any. `None` — the
    /// default, and what [`crate::loader::evaluate_pack`] sees — means every
    /// segmentation is done for real, which is the pre-cache behaviour.
    static MEMO: RefCell<Option<Memo>> = const { RefCell::new(None) };
}

/// `(base_line, BOM disposition, byte length, xxh3)` — see [`Memo`].
type MemoKey = (u32, u8, u32, u64);

fn memo_key(source: &str, base_line: u32, bom: FileBom) -> MemoKey {
    (
        base_line,
        bom.key(),
        u32::try_from(source.len()).unwrap_or(u32::MAX),
        xxhash_rust::xxh3::xxh3_64(source.as_bytes()),
    )
}

/// Look up a segmentation. `None` whenever no memo is installed.
pub(crate) fn memo_get(source: &str, base_line: u32, bom: FileBom) -> Option<Vec<Stmt>> {
    MEMO.with(|cell| {
        let memo = cell.borrow();
        memo.as_ref()?
            .entries
            .get(&memo_key(source, base_line, bom))
            .cloned()
    })
}

/// Record a segmentation. A no-op whenever no memo is installed.
pub(crate) fn memo_put(source: &str, base_line: u32, bom: FileBom, stmts: &[Stmt]) {
    MEMO.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(memo) = guard.as_mut() else {
            return;
        };
        let key = memo_key(source, base_line, bom);
        memo.parsed_something_new = true;
        if memo.entries.insert(key, stmts.to_vec()).is_none() {
            memo.order.push(key);
        }
    });
}

/// Run `body` with `seed` installed as this thread's memo, returning the
/// result and the memo as it ended up.
///
/// Restores whatever memo was installed before (there is none in practice —
/// loads do not nest — but leaving the slot as we found it keeps this a safe
/// thing to call from anywhere).
fn with_memo<T>(seed: Memo, body: impl FnOnce() -> T) -> (T, Memo) {
    let previous = MEMO.with(|cell| cell.borrow_mut().replace(seed));
    let out = body();
    let memo = MEMO.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), previous));
    (out, memo.unwrap_or_default())
}

// The on-disk format
//
// A flat, length-prefixed little-endian encoding. Hand-rolled rather than
// serde because the shape is four structs deep and the reader's real job is
// not decoding but *refusing* to decode: every length is checked against the
// bytes actually remaining, so a truncated or scrambled file yields `None`
// rather than a panic or a wrong parse.
//
//   header   MAGIC | FORMAT | key:u64 | entry_count:u32
//   entry    base_line:u32 | text_len:u32 | text_hash:u64 | stmts
//   stmts    count:u32 | Stmt*
//   Stmt     line:u32 | word_count:u32 | Word*
//   Word     line:u32 | braced:u8 | len:u32 | bytes

fn write_entry(path: &Path, key: u64, memo: &Memo) {
    if memo.is_empty() {
        return;
    }
    let mut buf: Vec<u8> = Vec::with_capacity(64 * 1024);
    buf.extend_from_slice(MAGIC);
    buf.push(FORMAT);
    buf.extend_from_slice(&key.to_le_bytes());
    buf.extend_from_slice(
        &u32::try_from(memo.order.len())
            .unwrap_or(u32::MAX)
            .to_le_bytes(),
    );
    for entry_key in &memo.order {
        let Some(stmts) = memo.entries.get(entry_key) else {
            continue;
        };
        let (base_line, bom, text_len, text_hash) = *entry_key;
        buf.extend_from_slice(&base_line.to_le_bytes());
        buf.push(bom);
        buf.extend_from_slice(&text_len.to_le_bytes());
        buf.extend_from_slice(&text_hash.to_le_bytes());
        put_stmts(&mut buf, stmts);
    }
    let _ = write_atomically(path, &buf);
}

fn put_stmts(buf: &mut Vec<u8>, stmts: &[Stmt]) {
    buf.extend_from_slice(&u32::try_from(stmts.len()).unwrap_or(u32::MAX).to_le_bytes());
    for stmt in stmts {
        buf.extend_from_slice(&stmt.line.to_le_bytes());
        buf.extend_from_slice(
            &u32::try_from(stmt.words.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        for word in &stmt.words {
            buf.extend_from_slice(&word.line.to_le_bytes());
            buf.push(u8::from(word.braced));
            buf.extend_from_slice(
                &u32::try_from(word.text.len())
                    .unwrap_or(u32::MAX)
                    .to_le_bytes(),
            );
            buf.extend_from_slice(word.text.as_bytes());
        }
    }
}

/// The unique component of [`write_atomically`]'s temporary filename.
///
/// Natively this is the process id, which is what every other scratch path in
/// this workspace uses, and the temp name keeps exactly the shape it always
/// had.
///
/// WASI has no pids. `std::process::id()` there is `unsupported::process::id`,
/// which **panics** ("no pids on this platform"), and the WASI language server
/// is built `panic = "abort"` — so the first spec-pack load of any session
/// whose cache directory happened to be writable killed the process outright
/// (`wasmtime run --dir <project> --env XDG_CACHE_HOME=…` aborted with status
/// 134 moments after `initialized`, having just created `spectcl/`). The
/// embedded packs alone are enough to reach it; nothing user-supplied is
/// needed. A realtime-clock reading plus a process-local sequence stands in —
/// the same pattern `tcl_cli_support::spec_import`'s scratch directories use —
/// and keeps the cross-process uniqueness [`write_atomically`]'s rename
/// depends on.
///
/// `wasm32-unknown-unknown` (the browser server) deliberately keeps the pid
/// spelling. It has no filesystem at all, so [`write_atomically`]'s
/// `create_dir_all` fails before reaching this; `SystemTime::now()` panics
/// there too, so trading one unreachable panic for another would buy nothing.
fn temp_name_tag() -> String {
    #[cfg(target_os = "wasi")]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("{nanos}-{seq}")
    }
    #[cfg(not(target_os = "wasi"))]
    {
        std::process::id().to_string()
    }
}

/// Write via a uniquely-named sibling and rename, so a reader never sees a
/// half-written entry and two servers writing the same pack cannot interleave.
fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        temp_name_tag()
    ));
    {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    match std::fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = std::fs::remove_file(&temp);
            Err(err)
        }
    }
}

/// A bounds-checked reader. Every `take` is fallible, so the decoder below can
/// be written as a chain of `?`s and cannot read past the buffer.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let slice = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Option<u64> {
        self.take(8)
            .map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    /// A length-prefixed count, refused when it could not possibly fit in what
    /// remains. Without this a corrupt `u32::MAX` count would ask for a 4-
    /// billion-element `Vec` before failing.
    fn count(&mut self, min_bytes_each: usize) -> Option<usize> {
        let n = self.u32()? as usize;
        let remaining = self.bytes.len().checked_sub(self.at)?;
        (n.checked_mul(min_bytes_each)? <= remaining).then_some(n)
    }

    fn string(&mut self) -> Option<String> {
        let len = self.count(1)?;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).ok()
    }
}

fn read_entry(path: &Path, key: u64) -> Option<Memo> {
    let bytes = std::fs::read(path).ok()?;
    let mut reader = Reader {
        bytes: &bytes,
        at: 0,
    };
    if reader.take(MAGIC.len())? != MAGIC || reader.u8()? != FORMAT {
        return None;
    }
    // The key is in the file as well as the filename: a hash-named file that
    // does not contain its own key is somebody else's, or a rename gone wrong.
    if reader.u64()? != key {
        return None;
    }
    let entries = reader.count(17)?;
    let mut memo = Memo::default();
    for _ in 0..entries {
        let base_line = reader.u32()?;
        let bom = reader.u8()?;
        let text_len = reader.u32()?;
        let text_hash = reader.u64()?;
        let stmts = get_stmts(&mut reader)?;
        let entry_key = (base_line, bom, text_len, text_hash);
        if memo.entries.insert(entry_key, stmts).is_none() {
            memo.order.push(entry_key);
        }
    }
    // Trailing bytes mean the file is not what it claims to be.
    (reader.at == bytes.len()).then_some(memo)
}

fn get_stmts(reader: &mut Reader<'_>) -> Option<Vec<Stmt>> {
    let count = reader.count(8)?;
    let mut stmts = Vec::with_capacity(count);
    for _ in 0..count {
        let line = reader.u32()?;
        let words = reader.count(9)?;
        let mut list = Vec::with_capacity(words);
        for _ in 0..words {
            let word_line = reader.u32()?;
            let braced = reader.u8()? != 0;
            let text = reader.string()?;
            list.push(Word {
                text,
                braced,
                line: word_line,
            });
        }
        stmts.push(Stmt { words: list, line });
    }
    Some(stmts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pack big enough to have real nesting: a `values` table, descriptors,
    /// subcommands and hover blocks all segment separately.
    const SOURCE: &str = r"
speclib mylib 1 {
    values sortmodes {
        value -ascii  {doc {byte order}}
        value -dict   {doc {dictionary order}}
    }
    command mylib::sort {
        synopsis {mylib::sort ?options? list}
        arity 1..
        option -mode -takes enum -values sortmodes
        option --
        subcommand indices {
            arity 1
            hover -summary {Return indices rather than elements.}
        }
        hover -summary {Sort a list.} -returns {The sorted list.}
    }
    command mylib::with_var {
        arity 2..3
        arg 0 -role varwrite
        arg 1 -role body
        traits {EVALUATES_CODE}
    }
}
";

    struct CacheDir(PathBuf);

    impl CacheDir {
        /// Point the cache at a private directory for the duration of a test.
        ///
        /// The redirect is process-global, so every test that takes one runs
        /// under [`LOCK`].
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("tcl-spectcl-cache-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            forget_snapshots();
            redirect_for_test(Some((dir.clone(), false)));
            Self(dir)
        }

        /// Switch the cache off without moving it.
        fn disable(&self) {
            redirect_for_test(Some((self.0.clone(), true)));
        }

        fn entries(&self) -> Vec<PathBuf> {
            let mut out = Vec::new();
            let mut stack = vec![self.0.clone()];
            while let Some(dir) = stack.pop() {
                let Ok(read) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for entry in read.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path.extension().is_some_and(|e| e == "pack") {
                        out.push(path);
                    }
                }
            }
            out.sort();
            out
        }
    }

    impl Drop for CacheDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
            forget_snapshots();
            redirect_for_test(None);
        }
    }

    use super::REDIRECT_LOCK as LOCK;

    /// The comparable shape of a load: what the pack says, and everything the
    /// loader said about it. `CommandSpec` is not `PartialEq`, so equality is
    /// asserted over this projection.
    fn shape(pack: &Pack) -> String {
        use std::fmt::Write as _;
        let mut out = format!("{} v{}\n", pack.name, pack.dsl_version);
        for command in &pack.commands {
            let _ = writeln!(
                out,
                "  {} arity {}..{} traits {:?} subs {}",
                command.spec.name,
                command.spec.arity.min,
                command.spec.arity.max,
                command.spec.traits,
                command.spec.subcommands.len()
            );
        }
        for notice in &pack.notices {
            let _ = writeln!(out, "  notice {notice}");
        }
        out
    }

    #[test]
    fn a_cold_load_writes_an_entry_and_a_warm_load_matches_it() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cache = CacheDir::new("roundtrip");

        let cold = evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
        assert_eq!(cache.entries().len(), 1, "a cold load writes one entry");

        // Drop the in-memory tier so the second load really reads the entry
        // rather than answering from the snapshot.
        forget_snapshots();
        let warm = evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
        assert_eq!(shape(&cold), shape(&warm));
        assert_eq!(
            shape(&crate::loader::evaluate_pack(SOURCE)),
            shape(&warm),
            "the cache never changes what a load produces"
        );
        assert_eq!(cache.entries().len(), 1, "a warm load rewrites nothing");
    }

    /// A redirect is the redirecting test's own: a load on another thread that
    /// holds no lock writes nothing into its directory.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn a_load_on_another_thread_stays_out_of_a_redirected_cache() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cache = CacheDir::new("other-thread");
        std::thread::spawn(|| evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted))
            .join()
            .expect("load on another thread");
        assert!(cache.entries().is_empty(), "{:?}", cache.entries());
        forget_snapshots();
        let _ = evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
        assert_eq!(cache.entries().len(), 1, "the redirecting thread's load");
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn evaluated_rows_replay_templated_packs_and_respect_trust() {
        use tcl_cache::ArtifactCache as IndexCache;

        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cache_dir = CacheDir::new("evaluated");
        let path = cache_dir.0.join("evaluated.redb");
        let db = IndexCache::open(&path).unwrap();
        let source = "speclib library 2.0 {\n foreach name {one two} {command library::$name {arity 1}}\n}\n";
        let locate = |path: &Path| Some(path.to_path_buf());
        let trusted =
            || evaluate_pack_file(source, Tier::Workspace, WorkspaceTrust::Trusted, &path);
        let (cold, report) = with_evaluated_cache(locate, false, trusted);
        assert_eq!(cold.commands.len(), 2);
        assert_eq!(report.pending.len(), 1);
        let record = report.pending.into_iter().next().unwrap().record;
        let row = record.row_key();
        let unsealed = record.snapshot.encode().unwrap();
        assert!(db.try_write_artifact(row, &unsealed, || true).unwrap());
        forget_snapshots();
        let (fallback, report) = with_evaluated_cache(locate, false, trusted);
        assert_eq!(
            report.restored, 0,
            "an ordinary row checksum cannot authorize replay"
        );
        assert_eq!(report.pending.len(), 1);
        assert_eq!(shape(&fallback), shape(&cold));

        let bytes = record.seal().unwrap();
        assert!(db.try_write_artifact(row, &bytes, || true).unwrap());
        assert!(cache_dir.entries().is_empty());
        forget_snapshots();
        let (warm, report) = with_evaluated_cache(locate, false, trusted);
        assert_eq!(report.restored, 1);
        assert!(report.pending.is_empty());
        assert_eq!(shape(&warm), shape(&cold));
        assert_eq!(
            crate::export::export_pack(&warm),
            crate::export::export_pack(&cold)
        );
        let (_, report) = with_evaluated_cache(locate, false, || {
            evaluate_pack_file(source, Tier::Workspace, WorkspaceTrust::Untrusted, &path)
        });
        assert_eq!(report.restored, 0);
    }

    #[test]
    fn an_edit_writes_a_second_entry_and_leaves_the_first() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cache = CacheDir::new("edit");

        let _ = evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
        let edited = SOURCE.replace("arity 2..3", "arity 2..4");
        let after = evaluate_pack_cached(&edited, Tier::Bundled, WorkspaceTrust::Trusted);

        assert_eq!(cache.entries().len(), 2, "an edit is a different key");
        assert_eq!(shape(&after), shape(&crate::loader::evaluate_pack(&edited)));
    }

    #[test]
    fn a_corrupt_entry_falls_back_to_a_fresh_parse() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cache = CacheDir::new("corrupt");
        let expected = shape(&crate::loader::evaluate_pack(SOURCE));

        let _ = evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
        forget_snapshots();
        let entry = cache.entries().pop().expect("one entry");
        let good = std::fs::read(&entry).expect("read entry");

        let mutations: Vec<(&str, Vec<u8>)> = vec![
            ("empty", Vec::new()),
            ("header only", good[..4].to_vec()),
            ("truncated mid-entry", good[..good.len() / 2].to_vec()),
            ("trailing garbage", [good.clone(), vec![0xff; 8]].concat()),
            (
                "wrong magic",
                [b"XXXXXXX".to_vec(), good[7..].to_vec()].concat(),
            ),
            ("wrong key", {
                let mut bytes = good.clone();
                bytes[8] ^= 0xff;
                bytes
            }),
            ("bogus count", {
                let mut bytes = good.clone();
                bytes[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
                bytes
            }),
            ("scrambled body", {
                let mut bytes = good.clone();
                let tail = bytes.len() - 1;
                bytes[24..tail].reverse();
                bytes
            }),
        ];

        for (what, bytes) in mutations {
            std::fs::write(&entry, &bytes).expect("write mutation");
            forget_snapshots();
            let loaded = evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
            assert_eq!(shape(&loaded), expected, "{what} must not change the load");
        }
    }

    #[test]
    fn a_write_failure_is_not_an_error() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cache = CacheDir::new("unwritable");
        // A *file* where the cache directory should be: every create_dir_all
        // under it fails, so nothing can ever be written.
        if let Some(parent) = cache.0.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&cache.0, b"not a directory").expect("place blocker");

        let loaded = evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
        assert_eq!(shape(&loaded), shape(&crate::loader::evaluate_pack(SOURCE)));
        let _ = std::fs::remove_file(&cache.0);
    }

    /// The temp-name tag has to be a plain filename component on every target,
    /// because [`write_atomically`] interpolates it into a sibling filename.
    /// Natively it is still the pid; on WASI it is a clock reading plus a
    /// sequence, because `std::process::id()` panics there and the WASI server
    /// aborts on panic.
    #[test]
    fn the_temp_name_tag_is_a_usable_filename_component() {
        let tag = temp_name_tag();
        assert!(!tag.is_empty(), "empty tag would collide across writers");
        assert!(
            !tag.contains(std::path::MAIN_SEPARATOR) && !tag.contains('/'),
            "{tag} is not a single path component"
        );
        assert!(
            tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
            "{tag} is not portable across filesystems"
        );
        #[cfg(not(target_os = "wasi"))]
        assert_eq!(
            tag,
            std::process::id().to_string(),
            "native shape unchanged"
        );
    }

    #[test]
    fn the_key_covers_the_build_and_the_tier_not_just_the_source() {
        let a = key_for(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
        let b = key_for(
            &SOURCE.replace("arity 1..", "arity 1..2"),
            Tier::Bundled,
            WorkspaceTrust::Trusted,
        );
        assert_ne!(a, b, "different sources key differently");
        assert_eq!(
            a,
            key_for(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted),
            "the same source keys the same"
        );

        // The provenance tier gates what the evaluation may register, so it is
        // part of the answer's identity and part of the key.
        assert_ne!(
            a,
            key_for(SOURCE, Tier::Workspace, WorkspaceTrust::Trusted),
            "the tier is part of the key"
        );
        // So is the trust state, where the tier reads it — and only there: a
        // bundled pack is the bundled tier's whatever the editor thinks of the
        // workspace, so its key does not split on the trust.
        assert_ne!(
            key_for(SOURCE, Tier::Workspace, WorkspaceTrust::Trusted),
            key_for(SOURCE, Tier::Workspace, WorkspaceTrust::Untrusted),
            "the workspace trust is part of the key"
        );
        assert_eq!(
            a,
            key_for(SOURCE, Tier::Bundled, WorkspaceTrust::Untrusted),
            "a tier that does not read the trust keys the same under either"
        );

        // The build stamp is genuinely mixed in: a digest of the source alone
        // would be a different number.
        let bare = xxhash_rust::xxh3::xxh3_64(SOURCE.as_bytes());
        assert_ne!(a, bare, "the key is not a plain digest of the source");
    }

    /// The two tiers key off one identity: the in-memory snapshot the first
    /// load leaves behind is found by a second load of the same bytes at the
    /// same tier, and *not* by one at another tier.
    #[test]
    fn the_two_tiers_share_one_identity() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cache = CacheDir::new("identity");
        let source = SOURCE.replace("mylib", "identitylib");

        let _ = evaluate_pack_cached(&source, Tier::Bundled, WorkspaceTrust::Trusted);
        assert!(snapshot_memoised(
            &source,
            Tier::Bundled,
            WorkspaceTrust::Trusted
        ));
        assert!(!snapshot_memoised(
            &source,
            Tier::Workspace,
            WorkspaceTrust::Trusted
        ));
        assert_eq!(cache.entries().len(), 1);

        // A load at the other tier is a different identity in both tiers.
        let _ = evaluate_pack_cached(&source, Tier::Workspace, WorkspaceTrust::Trusted);
        assert!(snapshot_memoised(
            &source,
            Tier::Workspace,
            WorkspaceTrust::Trusted
        ));
        assert_eq!(cache.entries().len(), 2);

        // And a load at the same tier under the other trust state is a third.
        assert!(!snapshot_memoised(
            &source,
            Tier::Workspace,
            WorkspaceTrust::Untrusted
        ));
        let _ = evaluate_pack_cached(&source, Tier::Workspace, WorkspaceTrust::Untrusted);
        assert!(snapshot_memoised(
            &source,
            Tier::Workspace,
            WorkspaceTrust::Untrusted
        ));
        assert_eq!(cache.entries().len(), 3);
        clear().expect("clear");
    }

    #[test]
    fn disabling_the_cache_changes_nothing_but_speed() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cache = CacheDir::new("disabled");
        cache.disable();
        let loaded = evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
        assert!(
            !snapshot_memoised(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted),
            "the disable switch turns off both tiers, not just the disk one"
        );
        assert_eq!(shape(&loaded), shape(&crate::loader::evaluate_pack(SOURCE)));
        assert!(cache.entries().is_empty(), "nothing was written");
    }

    #[test]
    fn the_cache_directory_is_under_the_os_cache_dir() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        redirect_for_test(None);
        if std::env::var_os(DIR_ENV).is_some_and(|v| !v.is_empty()) {
            // An operator-configured cache directory is by definition not the
            // platform default; there is nothing to assert about it.
            return;
        }
        let dir = dir();
        assert!(dir.ends_with("spectcl"), "{}", dir.display());
        assert!(
            dir.starts_with(tcl_userdirs::cache_dir()),
            "{}",
            dir.display()
        );
    }

    #[test]
    fn clearing_an_absent_cache_is_not_an_error() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cache = CacheDir::new("clear");
        let _ = evaluate_pack_cached(SOURCE, Tier::Bundled, WorkspaceTrust::Trusted);
        assert!(!cache.entries().is_empty());
        clear().expect("clear a populated cache");
        assert!(cache.entries().is_empty());
        clear().expect("clear an absent cache");
    }
}
