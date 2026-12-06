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

//! Cross-process ordering for clearing the entire index cache.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _};
use std::path::Path;

use super::{digest, is_digest, root_dir, write_sidecar};

const MAGIC: &[u8; 8] = b"TCLDROP1";
const JOURNAL: &str = "clear-generation";
const LOCK: &str = "clear.lock";

/// The cache-wide generation observed before computing saved facts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DropGeneration(Stamp);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stamp {
    Absent,
    Saved(u128),
    Damaged(u128),
}

impl DropGeneration {
    /// Capture the last clear, even when a particular database is absent.
    ///
    /// # Errors
    /// Returns an error when the cache-wide generation cannot be validated.
    pub fn capture() -> io::Result<Self> {
        capture_at(&root_dir())
    }

    /// Capture the clear generation of the store owning this database.
    ///
    /// # Errors
    /// Returns an error when the generation cannot be validated.
    pub fn capture_for(database: &Path) -> io::Result<Self> {
        capture_at(database_root(database))
    }

    /// Hold a shared guard through publication. A clear has the exclusive guard.
    /// `None` means the computation was superseded by a clear.
    ///
    /// # Errors
    /// Returns I/O errors or lock contention so the idle writer can retry.
    pub fn begin_write(self) -> io::Result<Option<File>> {
        self.begin_at(&root_dir())
    }

    /// Acquire the clear fence for the store containing this database.
    ///
    /// # Errors
    /// Returns I/O errors or lock contention so the idle writer can retry.
    pub fn begin_write_for(self, database: &Path) -> io::Result<Option<File>> {
        self.begin_at(database_root(database))
    }

    fn begin_at(self, root: &Path) -> io::Result<Option<File>> {
        let lock = open_lock(root)?;
        lock.try_lock_shared().map_err(io::Error::from)?;
        Ok((read(root)? == self).then_some(lock))
    }
}

pub(super) fn database_root(database: &Path) -> &Path {
    let parent = database
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let is_layer = parent
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|layer| matches!(layer, "ws" | "lib" | "artifacts"));
    let build = parent.parent().filter(|build| {
        build
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .and_then(|name| name.rsplit_once('-'))
            .is_some_and(|(_, fingerprint)| is_digest(fingerprint))
    });
    if is_layer && let Some(root) = build.and_then(Path::parent) {
        root
    } else {
        parent
    }
}

fn capture_at(root: &Path) -> io::Result<DropGeneration> {
    let stamp = read(root)?;
    // The marker is written before clearing the databases. Refuse a new
    // reader during that interval so it cannot replay rows about to be dropped.
    match File::open(root.join(LOCK)) {
        Ok(lock) => {
            lock.try_lock_shared().map_err(io::Error::from)?;
            Ok(stamp)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(stamp),
        Err(error) => Err(error),
    }
}

fn open_lock(root: &Path) -> io::Result<File> {
    fs::create_dir_all(root)?;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(LOCK))
}

fn read(root: &Path) -> io::Result<DropGeneration> {
    let path = root.join(JOURNAL);
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() => return Err(io::Error::other("invalid index clear journal")),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(DropGeneration(Stamp::Absent));
        }
        Err(error) => return Err(error),
    }
    let file = File::open(path)?;
    let mut bytes = Vec::with_capacity(41);
    file.take(41).read_to_end(&mut bytes)?;
    let stamp = if let Ok(bytes) = <[u8; 40]>::try_from(bytes.as_slice())
        && &bytes[..8] == MAGIC
        && bytes[24..] == digest(&bytes[..24]).to_le_bytes()
    {
        Stamp::Saved(u128::from_le_bytes(
            bytes[8..24].try_into().expect("generation is 16 bytes"),
        ))
    } else {
        // A corrupt marker supersedes earlier jobs. Fresh work can still save,
        // and the next explicit clear replaces the damaged marker atomically.
        Stamp::Damaged(digest(&bytes))
    };
    Ok(DropGeneration(stamp))
}

pub(super) fn advance(root: &Path) -> io::Result<(File, DropGeneration)> {
    let lock = lock_exclusive(root)?;
    let generation = publish(root)?;
    Ok((lock, generation))
}

pub(super) fn lock_exclusive(root: &Path) -> io::Result<File> {
    let lock = open_lock(root)?;
    lock.lock()?;
    Ok(lock)
}

pub(super) fn publish(root: &Path) -> io::Result<DropGeneration> {
    let mut bytes = [0; 40];
    bytes[..8].copy_from_slice(MAGIC);
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|error| io::Error::other(error.to_string()))?;
    bytes[8..24].copy_from_slice(&random);
    let checksum = digest(&bytes[..24]).to_le_bytes();
    bytes[24..].copy_from_slice(&checksum);
    write_sidecar(&root.join(JOURNAL), &bytes, true)?;
    Ok(DropGeneration(Stamp::Saved(u128::from_le_bytes(random))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_supersedes_work_even_if_no_database_has_been_created() {
        let temp = super::super::tests::TemporaryDirectory::new();
        let root = &temp.0;
        let previous = read(root).unwrap();
        let (lock, current) = advance(root).unwrap();
        assert_eq!(current, read(root).unwrap());
        assert_ne!(previous, current);
        assert!(current.begin_at(root).is_err());
        drop(lock);
        assert!(previous.begin_at(root).unwrap().is_none());
        assert!(current.begin_at(root).unwrap().is_some());
    }
}
