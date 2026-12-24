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

//! Record and validate filesystem input for native cache producers.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::vfs::{DirEntry, Metadata, SourceStore};
use tcl_lsp_core::workspace_index::persistence::{Probe, digest};

const MAX_PROBES: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Input {
    Bytes,
    Text,
    Directory,
    FileKind,
    CanonicalPath,
}

#[derive(Debug, Default)]
struct Observed {
    inputs: BTreeMap<(PathBuf, Input), Option<u128>>,
    complete: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Observation {
    Known(Option<u128>),
    Unverifiable,
}

/// File and directory results observed while computing a derived result.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Dependencies(Vec<(PathBuf, Input, Option<u128>)>);

#[derive(Debug)]
pub(crate) struct ProbeStore<'a> {
    source: &'a dyn SourceStore,
    bytes_only: bool,
    observed: Mutex<Observed>,
}

fn known<T>(result: &io::Result<T>, fingerprint: impl FnOnce(&T) -> Option<u128>) -> Observation {
    match result {
        Ok(value) => fingerprint(value).map_or(Observation::Unverifiable, |hash| {
            Observation::Known(Some(hash))
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Observation::Known(None),
        Err(_) => Observation::Unverifiable,
    }
}

fn listing(entries: &[DirEntry]) -> Option<u128> {
    serde_json::to_vec(entries).ok().map(|bytes| digest(&bytes))
}

impl Dependencies {
    pub(super) fn matches(&self, store: &dyn SourceStore) -> bool {
        self.0.len() <= MAX_PROBES
            && self.0.iter().all(|(path, kind, expected)| {
                let current = match kind {
                    Input::Bytes => known(&store.read(path), |bytes| Some(digest(bytes))),
                    Input::Text => known(&store.read_to_string(path), |text| {
                        Some(digest(text.as_bytes()))
                    }),
                    Input::Directory => known(&store.read_dir(path), |entries| listing(entries)),
                    Input::FileKind => known(&store.metadata(path), |metadata| {
                        Some(u128::from(metadata.is_dir))
                    }),
                    Input::CanonicalPath => known(&store.canonicalize(path), |path| {
                        path.to_str().map(|path| digest(path.as_bytes()))
                    }),
                };
                current == Observation::Known(*expected)
            })
    }
}

impl<'a> ProbeStore<'a> {
    pub(crate) fn new(source: &'a dyn SourceStore) -> Self {
        Self::with_scope(source, false)
    }

    pub(crate) fn bytes_only(source: &'a dyn SourceStore) -> Self {
        Self::with_scope(source, true)
    }

    fn with_scope(source: &'a dyn SourceStore, bytes_only: bool) -> Self {
        Self {
            source,
            bytes_only,
            observed: Mutex::new(Observed {
                complete: true,
                ..Observed::default()
            }),
        }
    }

    fn record(&self, path: &Path, kind: Input, observation: Observation) {
        let mut observed = self
            .observed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !observed.complete {
            return;
        }
        observed.complete = match observation {
            Observation::Known(fingerprint) => {
                let key = (path.to_owned(), kind);
                match observed.inputs.get(&key) {
                    Some(previous) => *previous == fingerprint,
                    None if observed.inputs.len() < MAX_PROBES => {
                        observed.inputs.insert(key, fingerprint);
                        true
                    }
                    None => false,
                }
            }
            Observation::Unverifiable => false,
        };
    }

    pub(crate) fn into_dependencies(self) -> Option<Dependencies> {
        let observed = self
            .observed
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        observed.complete.then(|| {
            Dependencies(
                observed
                    .inputs
                    .into_iter()
                    .map(|((path, kind), hash)| (path, kind, hash))
                    .collect(),
            )
        })
    }

    pub(crate) fn into_file_probes(self) -> Option<Vec<Probe>> {
        let observed = self
            .observed
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !self.bytes_only || !observed.complete {
            return None;
        }
        observed
            .inputs
            .into_iter()
            .map(|((path, _), hash)| {
                Some(Probe::from_digest(
                    path.into_os_string().into_string().ok()?,
                    hash,
                ))
            })
            .collect()
    }
}

impl SourceStore for ProbeStore<'_> {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let result = self.source.read(path);
        self.record(
            path,
            Input::Bytes,
            known(&result, |bytes| Some(digest(bytes))),
        );
        result
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        if self.bytes_only {
            return String::from_utf8(self.read(path)?)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error));
        }
        let result = self.source.read_to_string(path);
        self.record(
            path,
            Input::Text,
            known(&result, |text| Some(digest(text.as_bytes()))),
        );
        result
    }

    fn source_encoding(&self) -> Option<tcl_dialect::DeclaredEncoding> {
        self.source.source_encoding()
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        let result = self.source.read_dir(path);
        if self.bytes_only {
            return result;
        }
        self.record(
            path,
            Input::Directory,
            known(&result, |entries| listing(entries)),
        );
        result
    }

    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        let result = self.source.metadata(path);
        if self.bytes_only {
            return result;
        }
        self.record(
            path,
            Input::FileKind,
            known(&result, |metadata| Some(u128::from(metadata.is_dir))),
        );
        result
    }

    fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        self.source.write(path, contents)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.source.create_dir_all(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        let result = self.source.canonicalize(path);
        if self.bytes_only {
            return result;
        }
        self.record(
            path,
            Input::CanonicalPath,
            known(&result, |path| {
                path.to_str().map(|path| digest(path.as_bytes()))
            }),
        );
        result
    }
}
