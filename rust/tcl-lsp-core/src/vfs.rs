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

//! Where the server's *closed* files come from.
//!
//! Everything the editor has open lives in the server's document store and
//! never touches this module. What does touch it is the other half of the
//! picture: the file a `source` edge points at, the sibling the workspace scan
//! indexed, the `config.ini` a session layers under the editor's settings, the
//! `pkgIndex.tcl` the package database parsed, the `.tclspec` a pack was loaded
//! from. Natively those are all `std::fs` calls. In a browser worker there is
//! no `std::fs` to call — the host has the bytes and has to hand them over.
//!
//! [`SourceStore`] is that seam, and `tcl_lsp_server::Backend` holds exactly
//! one of them.
//!
//! * [`NativeStore`] is the native implementation and is a literal delegation
//!   to `std::fs` — the same calls, in the same order, returning the same
//!   `io::Error`s a direct call site would. A native server
//!   built with this module behaves byte-identically to one built without it;
//!   that is the whole specification of `NativeStore`, and any cleverness
//!   added to it (caching, path rewriting, normalisation) breaks it.
//! * [`MemoryStore`] is the browser implementation: a `PathBuf`-keyed byte map
//!   the host fills in over `postMessage`, plus a URI alias table so a file
//!   registered under the client's spelling of a URI is still found when the
//!   server re-derives a path from its own canonical spelling. A path the host
//!   never supplied reads as [`io::ErrorKind::NotFound`], which every call
//!   site here already treats as "that file contributes nothing" — the same
//!   answer a native server gives for a file that genuinely is not there.
//!
//! # Why the trait lives here
//!
//! It was born in `tcl-lsp-server`, where every call site was. Finishing the
//! seam moved the whole-workspace paths onto it, and two of those live below
//! the server: the package database ([`crate::package_resolver`]) and
//! `.tclspec` discovery (`tcl_spectcl::discovery`). `tcl-lsp-core` is the
//! lowest crate that can hold the trait *and both implementations* undivided —
//! [`SourceStore::read_source`] needs [`crate::source_decode`], so a home
//! below this crate would split the decode default off the trait.
//! `tcl-core-types`, the other leaf both dependants share, is `#![no_std]` and
//! cannot name `std::fs` at all; `tcl-platform` bans syscalls by charter and
//! already owns a host-filesystem trait, so a second one there would put two
//! owners of one axis in one crate. `tcl-spectcl` therefore depends on this
//! crate for the trait, and `tcl_lsp_server::vfs` re-exports it so the server's
//! own call sites did not move.
//!
//! # Scope
//!
//! Every path the server reads a closed file on now goes through the store:
//! the single-document chokepoints (the closed-file read behind
//! `read_document`, the decode-report comparison, `scan_disk_file`, the
//! `config.ini` layers, the `exportConfig` write, the notice line-range read,
//! the recovery-widening package read) **and** the whole-workspace ones — the
//! workspace folder scan, the package database
//! ([`scan_path_in`](crate::package_resolver::PackageResolver::scan_path_in) /
//! [`scan_tree_in`](crate::package_resolver::PackageResolver::scan_tree_in)),
//! the W120 / W123 package scans, and spec-pack discovery. A host that fills a
//! [`MemoryStore`] gets a real workspace session, not an empty one.
//!
//! The store-free spellings (`scan_path`, `scan_tree`,
//! `tcl_spectcl::discover`, `bundled::load_discovered`) survive as
//! [`NativeStore`] wrappers, the same shape `Backend::new` and
//! `Backend::with_store` use — native callers and their tests did not move, so
//! the store-taking form cannot change native behaviour by accident.
//!
//! What is deliberately still `std::fs`, because each is a capability a byte
//! map genuinely does not have: the compiled-pack disk cache
//! (`tcl_spectcl::cache`, a native-only speed-up that already no-ops when its
//! directory is unwritable), `std::env::current_exe`-relative bundled-pack
//! discovery and its `canonicalize` (see
//! `tcl_spectcl::discovery::VIRTUAL_PACK_MOUNT` for the store path that
//! replaces the former), and Tcl-installation discovery
//! ([`crate::tcl_install`], which probes for a native interpreter a browser has
//! no equivalent of).
//!
//! `docs/design/contracts/lsp-source-store.md` is the full contract.

use std::collections::HashMap;
use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, SystemTime};

use tcl_dialect::DeclaredEncoding;
use tcl_lexer::normalise_lone_cr;

use crate::source_decode::{DecodeReport, decode_source_as};

/// What a directory listing reports about one entry.
///
/// Deliberately smaller than `std::fs::DirEntry`: the callers only ever ask
/// for the path and the entry's kind, and a browser store has no honest answer
/// for anything more.
///
/// `is_dir` and `is_file` are the two questions `std::fs::FileType` answers,
/// and they are **both false** for a symlink — the walks that consult them (the
/// workspace scan and `.tclspec` discovery) ask `file_type().is_dir()` /
/// `.is_file()`, so a symlink is neither descended into nor indexed.
/// Collapsing them to one flag would silently start indexing symlinked
/// sources.
///
/// The package-index scan is the counter-example, and it is why these are not
/// the only kind test in the trait: it asked `path.is_dir()` on the entry, a
/// `stat` that *does* follow a symlink, because C Tcl's `auto_path` walk
/// descends a symlinked package directory. That caller uses
/// [`SourceStore::is_dir`] instead.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DirEntry {
    /// The entry's full path.
    pub path: PathBuf,
    /// Whether the entry is a directory, not following a symlink.
    pub is_dir: bool,
    /// Whether the entry is a regular file, not following a symlink.
    pub is_file: bool,
}

/// The subset of `std::fs::Metadata` this crate actually consults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metadata {
    /// Whether the path names a directory.
    pub is_dir: bool,
    /// The file's length in bytes (zero for a directory).
    pub len: u64,
    /// When the file was last changed, as exact as the store knows it. `None`
    /// where the store doesn't know.
    pub changed: Option<Changed>,
}

/// When a file was last changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Changed {
    /// The time of its contents, which a program can set.
    pub contents: SystemTime,
    /// The time of its directory data, where the system keeps one. No program
    /// can set it.
    pub inode: Option<(i64, i64)>,
}

impl Changed {
    fn of(meta: &std::fs::Metadata) -> Option<Self> {
        #[cfg(unix)]
        let inode = {
            use std::os::unix::fs::MetadataExt as _;
            Some((meta.ctime(), meta.ctime_nsec()))
        };
        #[cfg(not(unix))]
        let inode = None;
        let contents = meta.modified().ok()?;
        Some(Self { contents, inode })
    }

    /// Whether a later change is sure to have another time: a file that was
    /// changed just before `now` can change again within one tick of its clock.
    fn is_settled(&self, now: SystemTime) -> bool {
        let is_old = |time: SystemTime| now.duration_since(time).is_ok_and(|age| age > CLOCK_TICK);
        let inode = self.inode.map(|(seconds, _)| {
            SystemTime::UNIX_EPOCH + Duration::from_secs(seconds.try_into().unwrap_or(0))
        });
        is_old(self.contents) && inode.is_none_or(is_old)
    }
}

/// More than the coarsest clock of a file system (two seconds on FAT), with the
/// second that [`Changed::is_settled`] rounds off.
const CLOCK_TICK: Duration = Duration::from_secs(4);

/// The source of every file the server reads that the editor has not opened.
///
/// Implementations must be cheap to share (`Backend` holds an `Arc<dyn
/// SourceStore>` and clones it into blocking tasks) and must report a missing
/// path as [`io::ErrorKind::NotFound`] rather than panicking.
pub trait SourceStore: std::fmt::Debug + Send + Sync {
    /// Read a file's bytes.
    ///
    /// # Errors
    ///
    /// Propagates the underlying I/O error; a path the store does not hold is
    /// [`io::ErrorKind::NotFound`].
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// Read a file as UTF-8 text.
    ///
    /// # Errors
    ///
    /// As [`Self::read`], plus [`io::ErrorKind::InvalidData`] for bytes that
    /// are not valid UTF-8 — matching `std::fs::read_to_string`. Callers that
    /// must tolerate an ill-formed byte use [`Self::read_source`] instead.
    fn read_to_string(&self, path: &Path) -> io::Result<String>;

    /// List a directory's immediate entries, in unspecified order.
    ///
    /// An entry that cannot itself be read is **skipped**, not reported: every
    /// caller in the tree wrote `std::fs::read_dir(dir)?.flatten()`, so a
    /// mid-listing error costs that one entry and never the whole directory.
    ///
    /// `is_dir` is the entry's own type and does not follow a symlink —
    /// `std::fs::DirEntry::file_type`, not a `stat` of the target. A caller
    /// that wants the target's kind asks [`Self::is_dir`] with the entry path.
    ///
    /// # Errors
    ///
    /// Propagates the error of *opening* the directory.
    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>>;

    /// Report what a path is.
    ///
    /// # Errors
    ///
    /// Propagates the underlying I/O error; a path the store does not hold is
    /// [`io::ErrorKind::NotFound`].
    fn metadata(&self, path: &Path) -> io::Result<Metadata>;

    /// Replace a file's contents, creating it if needed.
    ///
    /// # Errors
    ///
    /// Propagates the underlying I/O error.
    fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()>;

    /// Create a directory and every missing parent.
    ///
    /// # Errors
    ///
    /// Propagates the underlying I/O error.
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;

    /// Whether the path names a readable file.
    fn is_file(&self, path: &Path) -> bool {
        self.metadata(path).is_ok_and(|m| !m.is_dir)
    }

    /// Whether the path names a readable directory.
    fn is_dir(&self, path: &Path) -> bool {
        self.metadata(path).is_ok_and(|m| m.is_dir)
    }

    /// Whether anything exists at the path.
    fn exists(&self, path: &Path) -> bool {
        self.metadata(path).is_ok()
    }

    /// The encoding the user declared for the script files this store reads
    /// (`tclLsp.sourceEncoding`). A wrapper answers with its inner store's.
    fn source_encoding(&self) -> Option<DeclaredEncoding> {
        None
    }

    /// Read script files in `encoding` from now on, returning whether that is
    /// a change. Only [`DeclaringStore`] takes a declaration.
    fn declare(&self, _encoding: Option<DeclaredEncoding>) -> bool {
        false
    }

    /// The text of a script file's `bytes`, through the shared lossy decoder.
    fn decode_source(&self, bytes: &[u8]) -> (String, DecodeReport) {
        decode_source_as(bytes, self.source_encoding())
    }

    /// Read a script file through [`Self::decode_source`].
    ///
    /// The counterpart of [`crate::source_decode::read_source_file`], and the
    /// reason it exists: a closed file with one ill-formed byte
    /// must still contribute its procs, its `source` edges, and its symbols,
    /// so decoding is lossy and only the *read* can fail.
    ///
    /// # Errors
    ///
    /// Propagates the underlying I/O error. Decoding itself never fails.
    fn read_source(&self, path: &Path) -> io::Result<(String, DecodeReport)> {
        Ok(self.decode_source(&self.read(path)?))
    }

    /// Whether the script file at `path` still holds `text`, whose lone
    /// carriage returns are line feeds. A store may answer without a read when
    /// the file didn't change since it read it.
    fn still_holds(&self, path: &Path, text: &str) -> bool {
        self.read_source(path)
            .is_ok_and(|(now, _)| normalise_lone_cr(&now) == text)
    }

    /// The path a file really is: `.` and `..` folded and, where the store
    /// has them, symlinks followed — `std::fs::canonicalize`. A store without
    /// links folds the path and reports whether it holds it.
    ///
    /// # Errors
    ///
    /// As [`Self::metadata`]: a path the store does not hold is
    /// [`io::ErrorKind::NotFound`].
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        let path = lexically_normalise(path);
        self.metadata(&path).map(|_| path)
    }
}

/// Fold `.` and `..` segments lexically (no filesystem access). A leading `..`
/// with nothing to pop is preserved so a path that escapes its root still
/// resolves to a stable, comparable form.
#[must_use]
pub fn lexically_normalise(path: &Path) -> PathBuf {
    let mut out: Vec<Component<'_>> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => match out.last() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                _ => out.push(comp),
            },
            other => out.push(other),
        }
    }
    if out.is_empty() {
        return PathBuf::from(".");
    }
    out.iter().collect()
}

/// The real filesystem — a direct delegation to `std::fs`.
///
/// Every method is the plain `std::fs` call. Nothing is cached, rewritten, or
/// normalised: the native server's behaviour is defined to be `std::fs`'s.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeStore;

impl SourceStore for NativeStore {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(path)?.flatten() {
            let kind = entry.file_type();
            out.push(DirEntry {
                path: entry.path(),
                is_dir: kind.as_ref().is_ok_and(std::fs::FileType::is_dir),
                is_file: kind.as_ref().is_ok_and(std::fs::FileType::is_file),
            });
        }
        Ok(out)
    }

    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        let meta = std::fs::metadata(path)?;
        Ok(Metadata {
            is_dir: meta.is_dir(),
            len: meta.len(),
            changed: Changed::of(&meta),
        })
    }

    fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        std::fs::write(path, contents)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }
}

/// A store whose script files are in the encoding the user declared, which
/// may change while the session runs.
#[derive(Debug)]
pub struct DeclaringStore {
    inner: Arc<dyn SourceStore>,
    encoding: RwLock<Option<DeclaredEncoding>>,
    /// What the script files held when they were last read.
    seen: Mutex<HashMap<PathBuf, Seen>>,
}

/// A script file as it was read, for [`SourceStore::still_holds`].
#[derive(Debug)]
struct Seen {
    len: u64,
    changed: Changed,
    encoding: Option<DeclaredEncoding>,
    /// The hash of its text with normalised line ends.
    text: u64,
}

fn hash_of(text: &str) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one(text)
}

impl DeclaringStore {
    /// `inner`, with no encoding declared.
    #[must_use]
    pub fn new(inner: Arc<dyn SourceStore>) -> Self {
        Self {
            inner,
            encoding: RwLock::default(),
            seen: Mutex::default(),
        }
    }

    fn seen(&self) -> MutexGuard<'_, HashMap<PathBuf, Seen>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SourceStore for DeclaringStore {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.inner.read(path)
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        self.inner.read_to_string(path)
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

    fn source_encoding(&self) -> Option<DeclaredEncoding> {
        *self.encoding.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn declare(&self, encoding: Option<DeclaredEncoding>) -> bool {
        let mut declared = self
            .encoding
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *declared, encoding) != encoding
    }

    fn read_source(&self, path: &Path) -> io::Result<(String, DecodeReport)> {
        // Asked before the read, so a change during it makes the two differ.
        let before = self.metadata(path).ok();
        let changed = before
            .and_then(|meta| meta.changed)
            .filter(|changed| changed.is_settled(SystemTime::now()));
        let encoding = self.source_encoding();
        let (text, report) = decode_source_as(&self.read(path)?, encoding);
        if let (Some(before), Some(changed)) = (before, changed) {
            let seen = Seen {
                len: before.len,
                changed,
                encoding,
                text: hash_of(&normalise_lone_cr(&text)),
            };
            self.seen().insert(path.to_path_buf(), seen);
        } else {
            self.seen().remove(path);
        }
        Ok((text, report))
    }

    fn still_holds(&self, path: &Path, text: &str) -> bool {
        let Ok(now) = self.metadata(path) else {
            return false;
        };
        let encoding = self.source_encoding();
        let is_unchanged = self.seen().get(path).is_some_and(|seen| {
            seen.len == now.len
                && Some(seen.changed) == now.changed
                && seen.encoding == encoding
                && seen.text == hash_of(text)
        });
        is_unchanged
            || (self.read_source(path)).is_ok_and(|(now, _)| normalise_lone_cr(&now) == text)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.inner.canonicalize(path)
    }
}

/// An in-memory filesystem the host fills in.
///
/// Two tables. `files` maps a path to its bytes and is what every
/// [`SourceStore`] method consults. `aliases` maps a URI string to the path it
/// was registered under, because the two spellings of one file — the client's
/// URI and the path the server re-derives from its own canonical URI — are not
/// guaranteed to round-trip through `Uri::to_file_path` on every platform. A
/// host that registers content by URI can therefore always find it again.
///
/// Directories are implicit: a path is a directory exactly when some stored
/// file is under it, which is enough for [`SourceStore::read_dir`] and
/// [`SourceStore::is_dir`] and avoids the host having to declare a tree.
#[derive(Debug, Default)]
pub struct MemoryStore {
    files: Mutex<HashMap<PathBuf, Vec<u8>>>,
    aliases: Mutex<HashMap<String, PathBuf>>,
}

impl MemoryStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add or replace a file's bytes.
    pub fn upsert(&self, path: impl Into<PathBuf>, contents: impl Into<Vec<u8>>) {
        let path = path.into();
        Self::lock(&self.files).insert(path, contents.into());
    }

    /// Add or replace a file's bytes, and record `uri` as another name for it.
    pub fn upsert_uri(&self, uri: &str, path: impl Into<PathBuf>, contents: impl Into<Vec<u8>>) {
        let path = path.into();
        Self::lock(&self.aliases).insert(uri.to_owned(), path.clone());
        Self::lock(&self.files).insert(path, contents.into());
    }

    /// Forget a file. Returns whether anything was stored under `path`.
    pub fn remove(&self, path: &Path) -> bool {
        Self::lock(&self.files).remove(path).is_some()
    }

    /// Forget the file registered under `uri`, whatever path it was stored at.
    /// Returns whether anything was removed.
    pub fn remove_uri(&self, uri: &str) -> bool {
        let path = Self::lock(&self.aliases).remove(uri);
        path.is_some_and(|p| self.remove(&p))
    }

    /// The path `uri` was registered under, if any.
    #[must_use]
    pub fn path_for_uri(&self, uri: &str) -> Option<PathBuf> {
        Self::lock(&self.aliases).get(uri).cloned()
    }

    /// How many files the store holds.
    #[must_use]
    pub fn len(&self) -> usize {
        Self::lock(&self.files).len()
    }

    /// Whether the store holds no files.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Take a lock, recovering from a poisoned one.
    ///
    /// A poisoned lock here means a panic while the map was borrowed. The map
    /// is a plain `HashMap` with no cross-entry invariant, so the worst a
    /// poisoning can have left behind is a half-finished insert — nothing that
    /// makes the remaining entries wrong. Refusing to serve any file at all
    /// after one panic would be the larger failure.
    fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        mutex
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn not_found(path: &Path) -> io::Error {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} is not in the in-memory source store", path.display()),
        )
    }
}

impl SourceStore for MemoryStore {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        Self::lock(&self.files)
            .get(path)
            .cloned()
            .ok_or_else(|| Self::not_found(path))
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        String::from_utf8(self.read(path)?)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        let files = Self::lock(&self.files);
        let mut seen: HashMap<PathBuf, bool> = HashMap::new();
        for stored in files.keys() {
            let Ok(rest) = stored.strip_prefix(path) else {
                continue;
            };
            let mut parts = rest.components();
            let Some(first) = parts.next() else { continue };
            let child = path.join(first.as_os_str());
            let is_dir = parts.next().is_some();
            seen.entry(child)
                .and_modify(|d| *d = *d || is_dir)
                .or_insert(is_dir);
        }
        if seen.is_empty() && !files.keys().any(|stored| stored.starts_with(path)) {
            return Err(Self::not_found(path));
        }
        Ok(seen
            .into_iter()
            .map(|(path, is_dir)| DirEntry {
                path,
                is_dir,
                is_file: !is_dir,
            })
            .collect())
    }

    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        let files = Self::lock(&self.files);
        if let Some(bytes) = files.get(path) {
            return Ok(Metadata {
                is_dir: false,
                len: bytes.len() as u64,
                changed: None,
            });
        }
        if files.keys().any(|stored| stored.starts_with(path)) {
            return Ok(Metadata {
                is_dir: true,
                len: 0,
                changed: None,
            });
        }
        Err(Self::not_found(path))
    }

    fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        self.upsert(path, contents.to_vec());
        Ok(())
    }

    fn create_dir_all(&self, _path: &Path) -> io::Result<()> {
        // Directories are implied by the files under them, so there is nothing
        // to create and nothing that can fail.
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Changed, DeclaringStore, DirEntry, MemoryStore, Metadata, NativeStore, SourceStore,
        lexically_normalise,
    };
    use std::io;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, SystemTime};

    /// One file with a clock that the test sets.
    #[derive(Debug)]
    struct Clocked {
        file: Mutex<(&'static str, Changed)>,
        reads: AtomicUsize,
    }

    impl SourceStore for Clocked {
        fn read(&self, _path: &Path) -> io::Result<Vec<u8>> {
            self.reads.fetch_add(1, Ordering::Relaxed);
            Ok(self.file.lock().unwrap().0.into())
        }
        fn read_to_string(&self, _path: &Path) -> io::Result<String> {
            unimplemented!()
        }
        fn read_dir(&self, _path: &Path) -> io::Result<Vec<DirEntry>> {
            unimplemented!()
        }
        fn metadata(&self, _path: &Path) -> io::Result<Metadata> {
            let (text, changed) = *self.file.lock().unwrap();
            Ok(Metadata {
                is_dir: false,
                len: text.len() as u64,
                changed: Some(changed),
            })
        }
        fn write(&self, _path: &Path, _contents: &[u8]) -> io::Result<()> {
            unimplemented!()
        }
        fn create_dir_all(&self, _path: &Path) -> io::Result<()> {
            unimplemented!()
        }
    }

    #[test]
    fn a_file_that_did_not_change_is_not_read_again() {
        let path = Path::new("/w/a.tcl");
        let now = SystemTime::now();
        let at = |contents: SystemTime, inode: SystemTime| {
            let inode = inode.duration_since(SystemTime::UNIX_EPOCH).unwrap();
            let inode = (inode.as_secs().cast_signed(), inode.subsec_nanos().into());
            let inode = Some(inode);
            Changed { contents, inode }
        };
        let old = now - Duration::from_hours(1);
        let nanosecond = Duration::from_nanos(1);
        let inner = Arc::new(Clocked {
            file: Mutex::new(("set a\r1", at(old, old))),
            reads: AtomicUsize::new(0),
        });
        let store = DeclaringStore::new(Arc::clone(&inner) as Arc<dyn SourceStore>);
        let holds = |text| {
            let before = inner.reads.load(Ordering::Relaxed);
            let holds = store.still_holds(path, text);
            (holds, inner.reads.load(Ordering::Relaxed) - before)
        };
        let set = |text, changed| *inner.file.lock().unwrap() = (text, changed);

        assert_eq!(holds("set a\n1"), (true, 1));
        assert_eq!(holds("set a\n1"), (true, 0));
        assert_eq!(holds("set a\n2"), (false, 1));
        for changed in [at(old + nanosecond, old), at(old, old + nanosecond)] {
            set("set a\r1", at(old, old));
            assert!(holds("set a\n1").0);
            set("set a\r2", changed);
            assert_eq!(holds("set a\n1"), (false, 1));
        }
        set("set a\r1", at(old, old));
        assert!(holds("set a\n1").0);
        assert!(store.declare(crate::source_decode::declare("iso8859-1")));
        assert_eq!(holds("set a\n1"), (true, 1));
        // It can change again within one tick of the clock.
        for changed in [at(now, old), at(old, now)] {
            set("set a\r1", changed);
            assert_eq!(holds("set a\n1"), (true, 1));
            set("set a\r2", changed);
            assert_eq!(holds("set a\n1"), (false, 1));
        }
    }

    #[test]
    fn the_real_store_knows_when_a_file_changed() {
        let path = std::env::temp_dir().join(format!("changed-{}.tcl", std::process::id()));
        std::fs::write(&path, "set a 1").unwrap();
        let before = NativeStore.metadata(&path).unwrap().changed.unwrap();
        let hour = Duration::from_hours(1);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(before.contents - hour).unwrap();
        let after = NativeStore.metadata(&path).unwrap().changed.unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(before.contents.duration_since(after.contents).unwrap() >= hour);
        // Its contents may have changed a moment ago, whatever their time says.
        assert!(!cfg!(unix) || !after.is_settled(before.contents));
        assert!(after.is_settled(before.contents + hour));
    }

    #[test]
    fn a_stored_file_reads_back() {
        let store = MemoryStore::new();
        store.upsert("/w/a.tcl", b"puts hi\n".to_vec());
        assert_eq!(
            store.read_to_string(Path::new("/w/a.tcl")).expect("stored"),
            "puts hi\n"
        );
        assert!(store.is_file(Path::new("/w/a.tcl")));
        assert!(!store.is_dir(Path::new("/w/a.tcl")));
    }

    #[test]
    fn a_missing_file_is_not_found_rather_than_a_panic() {
        let store = MemoryStore::new();
        let err = store.read(Path::new("/w/gone.tcl")).expect_err("missing");
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn a_declared_encoding_reads_script_files_and_leaves_other_text_alone() {
        let memory = MemoryStore::new();
        let path = Path::new("/w/latin.tcl");
        memory.write(path, "É".as_bytes()).expect("write");
        let store = DeclaringStore::new(Arc::new(memory));
        let source = |store: &DeclaringStore| store.read_source(path).expect("read").0;
        assert_eq!(source(&store), "É");
        let latin1 = crate::source_decode::declare("iso8859-1");
        assert!(store.declare(latin1));
        assert!(!store.declare(latin1));
        assert_eq!(source(&store), "\u{c3}\u{89}");
        assert_eq!(store.read_to_string(path).expect("read"), "É");
    }

    #[test]
    fn an_ill_formed_byte_still_decodes_through_read_source() {
        let store = MemoryStore::new();
        store.upsert("/w/latin.tcl", vec![b'p', 0xFF, b'\n']);
        let (text, report) = store
            .read_source(Path::new("/w/latin.tcl"))
            .expect("stored");
        assert!(text.contains('p'));
        assert!(!report.is_faithful());
    }

    #[test]
    fn a_uri_alias_finds_the_file_again() {
        let store = MemoryStore::new();
        store.upsert_uri("file:///w/a.tcl", "/w/a.tcl", b"set x 1\n".to_vec());
        assert_eq!(
            store.path_for_uri("file:///w/a.tcl").expect("alias"),
            Path::new("/w/a.tcl")
        );
        assert!(store.remove_uri("file:///w/a.tcl"));
        assert!(!store.exists(Path::new("/w/a.tcl")));
    }

    #[test]
    fn directories_are_implied_by_the_files_under_them() {
        let store = MemoryStore::new();
        store.upsert("/w/lib/a.tcl", b"".to_vec());
        store.upsert("/w/b.tcl", b"".to_vec());
        assert!(store.is_dir(Path::new("/w")));
        let mut names: Vec<_> = store
            .read_dir(Path::new("/w"))
            .expect("listing")
            .into_iter()
            .map(|e| (e.path, e.is_dir))
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                (Path::new("/w/b.tcl").to_path_buf(), false),
                (Path::new("/w/lib").to_path_buf(), true),
            ]
        );
    }

    #[test]
    fn a_write_is_readable_again() {
        let store = MemoryStore::new();
        store
            .write(Path::new("/cfg/config.ini"), b"[features]\n")
            .expect("write");
        assert_eq!(
            store
                .read_to_string(Path::new("/cfg/config.ini"))
                .expect("written"),
            "[features]\n"
        );
    }

    #[test]
    fn the_native_store_is_std_fs() {
        let dir = std::env::temp_dir().join("tcl-lsp-vfs-native-store");
        let store = NativeStore;
        store.create_dir_all(&dir).expect("mkdir");
        let file = dir.join("probe.tcl");
        store.write(&file, b"proc p {} {}\n").expect("write");
        assert_eq!(store.read_to_string(&file).expect("read"), "proc p {} {}\n");
        assert!(store.is_dir(&dir));
        assert!(
            store
                .read_dir(&dir)
                .expect("listing")
                .iter()
                .any(|e| e.path == file)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dot_dot_folds_without_touching_the_disk() {
        assert_eq!(
            lexically_normalise(Path::new("/w/pkg/../../outside.tcl")),
            Path::new("/outside.tcl")
        );
        assert_eq!(lexically_normalise(Path::new("a/./b/..")), Path::new("a"));
    }

    #[test]
    fn a_store_without_links_canonicalises_by_folding() {
        let store = MemoryStore::new();
        store.upsert("/w/a.tcl", b"".to_vec());
        assert_eq!(
            store
                .canonicalize(Path::new("/w/lib/../a.tcl"))
                .expect("held"),
            Path::new("/w/a.tcl")
        );
        let err = store
            .canonicalize(Path::new("/w/gone.tcl"))
            .expect_err("missing");
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    }

    #[cfg(unix)]
    #[test]
    fn the_native_store_follows_a_symlink() {
        let dir = std::env::temp_dir().join("tcl-lsp-vfs-native-symlink");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("w")).expect("mkdir");
        std::fs::write(dir.join("outside.tcl"), b"").expect("write");
        std::os::unix::fs::symlink(dir.join("outside.tcl"), dir.join("w/link.tcl"))
            .expect("symlink");
        let real = NativeStore
            .canonicalize(&dir.join("w/link.tcl"))
            .expect("resolves");
        assert_eq!(
            real,
            std::fs::canonicalize(dir.join("outside.tcl")).expect("target")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
