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

//! Authenticated executable payloads on the same redb artifact store.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;

use super::{ArtifactReader, CacheFormat, IndexReader, digest};

const MAGIC: &[u8; 8] = b"TCLIDXE2";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Code,
    Evaluation,
}

impl Kind {
    fn byte(self) -> u8 {
        match self {
            Self::Code => 1,
            Self::Evaluation => 2,
        }
    }

    fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::Code),
            2 => Some(Self::Evaluation),
            _ => None,
        }
    }
}
const TAG_BYTES: usize = 32;

/// A source- and trust-scoped adapter for executable payloads. Each app owns
/// its own idle queue and can use this adapter to seal rows before committing.
#[derive(Clone, Debug)]
pub struct ExecutableCache {
    path: PathBuf,
    scope: u128,
}

impl ExecutableCache {
    /// Scope a database's executable rows to one source and set of capabilities.
    #[must_use]
    pub fn new(path: PathBuf, inputs: &[u8]) -> Self {
        let mut scope = xxhash_rust::xxh3::Xxh3::new();
        scope.update(&digest(path.as_os_str().as_encoded_bytes()).to_le_bytes());
        scope.update(&(usize::BITS).to_le_bytes());
        scope.update(inputs);
        Self {
            path,
            scope: scope.digest128(),
        }
    }

    /// Map an executable key into this database without colliding with other layers.
    #[must_use]
    pub fn row_key(&self, key: u128) -> u128 {
        let mut input = [0; 40];
        input[..8].copy_from_slice(MAGIC);
        input[8..24].copy_from_slice(&self.scope.to_le_bytes());
        input[24..].copy_from_slice(&key.to_le_bytes());
        digest(&input)
    }

    /// Fetch and authenticate executable bytes. An ordinary artifact checksum
    /// alone cannot grant permission to execute a file supplied by a workspace.
    #[must_use]
    pub fn restore(&self, key: u128) -> Option<Vec<u8>> {
        self.restore_from(&ArtifactReader::open(&self.path).ok()?, key)
    }

    /// Authenticate a payload through a reader the caller already opened.
    #[must_use]
    pub fn restore_from<F: CacheFormat>(
        &self,
        reader: &IndexReader<F>,
        key: u128,
    ) -> Option<Vec<u8>> {
        let row_key = self.row_key(key);
        let bytes = reader.artifact(row_key)?;
        verify(row_key, &bytes).map(|artifact| artifact.bytes.to_owned())
    }

    /// Authenticate compiled bytecode together with the digest of its root source.
    #[must_use]
    pub fn seal(&self, key: u128, source_digest: u128, payload: Vec<u8>) -> Option<Vec<u8>> {
        self.seal_kind(key, source_digest, payload, Kind::Code)
    }

    /// Authenticate evaluated registrations and their original source digest.
    #[must_use]
    pub fn seal_evaluation(
        &self,
        key: u128,
        source_digest: u128,
        payload: Vec<u8>,
    ) -> Option<Vec<u8>> {
        self.seal_kind(key, source_digest, payload, Kind::Evaluation)
    }

    fn seal_kind(
        &self,
        key: u128,
        source_digest: u128,
        payload: Vec<u8>,
        kind: Kind,
    ) -> Option<Vec<u8>> {
        let mut mac = mac(self.row_key(key), true)?;
        let source = source_digest.to_le_bytes();
        mac.update(&[kind.byte()]);
        mac.update(&source);
        mac.update(&payload);
        let mut sealed =
            Vec::with_capacity(MAGIC.len() + 1 + source.len() + payload.len() + TAG_BYTES);
        sealed.extend_from_slice(MAGIC);
        sealed.push(kind.byte());
        sealed.extend(source);
        sealed.extend(payload);
        sealed.extend_from_slice(&mac.finalize().into_bytes());
        Some(sealed)
    }
}

#[must_use]
pub fn verified_if_executable(key: u128, payload: &[u8]) -> bool {
    !is_executable(payload) || verify(key, payload).is_some()
}

#[must_use]
pub fn is_executable(payload: &[u8]) -> bool {
    payload.starts_with(MAGIC)
}

#[must_use]
pub fn kind(payload: &[u8]) -> Option<Kind> {
    let (&tag, _) = payload.strip_prefix(MAGIC)?.split_first()?;
    Kind::from_byte(tag)
}

pub struct Verified<'a> {
    pub source_digest: u128,
    pub bytes: &'a [u8],
}

#[must_use]
pub fn verify(key: u128, raw: &[u8]) -> Option<Verified<'_>> {
    let kind = kind(raw)?;
    let (source, bytes) = raw.get(MAGIC.len() + 1..)?.split_first_chunk::<16>()?;
    let size = bytes.len().checked_sub(TAG_BYTES)?;
    let (payload, tag) = bytes.split_at(size);
    let mut mac = mac(key, false)?;
    mac.update(&[kind.byte()]);
    mac.update(source);
    mac.update(payload);
    mac.verify_slice(tag).ok()?;
    Some(Verified {
        source_digest: u128::from_le_bytes(*source),
        bytes: payload,
    })
}

fn mac(key: u128, create: bool) -> Option<Hmac<Sha256>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(local_key(create)?).ok()?;
    mac.update(MAGIC);
    mac.update(&key.to_le_bytes());
    Some(mac)
}

fn local_key(create: bool) -> Option<&'static [u8; 32]> {
    static KEY: OnceLock<[u8; 32]> = OnceLock::new();
    if let Some(key) = KEY.get() {
        return Some(key);
    }
    let path = tcl_userdirs::cache_dir().join("executable-index-key");
    if create && fs::symlink_metadata(&path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
        let _ = create_key(&path);
    }
    let _ = KEY.set(read_key(&path).ok()?);
    KEY.get()
}

fn read_key(path: &Path) -> io::Result<[u8; 32]> {
    let check = |metadata: fs::Metadata| {
        if !metadata.is_file() || metadata.len() != 32 {
            return Err(io::Error::other("invalid executable index key"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            if metadata.uid() != rustix::process::geteuid().as_raw() || metadata.mode() & 0o077 != 0
            {
                return Err(io::Error::other("executable index key is not private"));
            }
        }
        Ok(())
    };
    check(fs::symlink_metadata(path)?)?;
    let mut file = File::open(path)?;
    check(file.metadata()?)?;
    let mut key = [0; 32];
    file.read_exact(&mut key)?;
    Ok(key)
}

fn create_key(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("no executable index key directory"))?;
    fs::create_dir_all(parent)?;
    let mut key = [0; 32];
    getrandom::fill(&mut key).map_err(|error| io::Error::other(error.to_string()))?;
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).map_err(|error| io::Error::other(error.to_string()))?;
    let temp = path.with_extension(format!("tmp-{:032x}", u128::from_le_bytes(nonce)));
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&temp)?;
    let result = (|| {
        file.write_all(&key)?;
        file.sync_all()?;
        drop(file);
        fs::hard_link(&temp, path)?;
        #[cfg(unix)]
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    let _ = fs::remove_file(temp);
    result
}
