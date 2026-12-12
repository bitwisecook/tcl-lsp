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

//! Read-only configuration views of BIG-IP snapshots.

use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tcl_bigip::{model::ModelObject, parser::parse_bigip_conf, value::Endpoint};
use tcl_bigip_io::{
    PassphraseOptions, UcsError, decrypt_if_encrypted, is_pgp_bytes, resolve_passphrase,
    ucs::{ConfigMember, config_members},
};

use crate::lifecycle::{Kind, ObjectId, Observation};

const INPUT_LIMIT: u64 = 256 * 1024 * 1024;
const CONFIG_LIMIT: u64 = 32 * 1024 * 1024;
const EXPANDED_LIMIT: u64 = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Scf,
    Ucs,
    Qkview,
}

#[derive(Debug, Serialize)]
pub struct Provenance {
    pub format: Format,
    pub path: PathBuf,
    pub sha256: String,
    pub members: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("reading snapshot {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("snapshot size exceeds its input limit")]
    Size,
    #[error("configuration is not UTF-8: {0}")]
    Encoding(#[from] std::str::Utf8Error),
    #[error(transparent)]
    Container(#[from] UcsError),
}

/// Configuration sources and provenance shared by archive readers.
pub struct ArchiveSnapshot {
    pub provenance: Provenance,
    pub sources: Vec<ConfigMember>,
}

impl ArchiveSnapshot {
    /// Open an explicit snapshot format. The path and digest identify the input,
    /// without treating the filesystem timestamp as an appliance timestamp.
    ///
    /// # Errors
    /// Rejects unreadable, oversized, malformed or unsupported archive inputs.
    pub fn open(
        path: &Path,
        format: Format,
        passphrase: &PassphraseOptions,
    ) -> Result<Self, Error> {
        let mut bytes = Vec::new();
        let read_error = |source| Error::Read {
            path: path.to_owned(),
            source,
        };
        let metadata = std::fs::metadata(path).map_err(read_error)?;
        if !metadata.is_file() {
            return Err(read_error(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "expected a regular configuration snapshot file",
            )));
        }
        let limit = if matches!(format, Format::Scf) {
            CONFIG_LIMIT
        } else {
            INPUT_LIMIT
        };
        if metadata.len() > limit {
            return Err(Error::Size);
        }
        File::open(path)
            .map_err(read_error)?
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(read_error)?;
        if bytes.len() as u64 > limit {
            return Err(Error::Size);
        }
        let sources = if matches!(format, Format::Scf) {
            vec![ConfigMember {
                path: "snapshot.scf".into(),
                partition: "Common".into(),
                source: std::str::from_utf8(&bytes)?.to_owned(),
            }]
        } else {
            let decrypted;
            let decoded = if matches!(format, Format::Ucs) && is_pgp_bytes(&bytes) {
                decrypted = decrypt_if_encrypted(
                    &bytes,
                    &|| resolve_passphrase(passphrase),
                    "UCS snapshot",
                )?;
                &decrypted
            } else {
                &bytes
            };
            config_members(decoded, CONFIG_LIMIT, EXPANDED_LIMIT)?
        };
        let members = if matches!(format, Format::Scf) {
            Vec::new()
        } else {
            sources.iter().map(|member| member.path.clone()).collect()
        };
        Ok(Self {
            provenance: Provenance {
                format,
                path: path.to_owned(),
                sha256: hex::encode(Sha256::digest(&bytes)),
                members,
            },
            sources,
        })
    }
}

pub struct ArchiveDriver {
    provenance: Provenance,
    objects: BTreeMap<(Kind, String), Option<ModelObject>>,
}

impl ArchiveDriver {
    /// Open a read-only archive for estate preview.
    ///
    /// # Errors
    /// Rejects unreadable, oversized, malformed or unsupported archive inputs.
    pub fn open(
        path: &Path,
        format: Format,
        passphrase: &PassphraseOptions,
    ) -> Result<Self, Error> {
        let ArchiveSnapshot {
            provenance,
            sources,
        } = ArchiveSnapshot::open(path, format, passphrase)?;
        let mut driver = Self {
            provenance,
            objects: BTreeMap::new(),
        };
        for member in sources {
            driver.add(&member.source, &member.partition);
        }
        Ok(driver)
    }

    fn add(&mut self, source: &str, partition: &str) {
        for row in parse_bigip_conf(source, partition).objects {
            let Some(kind) = model_kind(&row.object) else {
                continue;
            };
            self.objects
                .entry((kind, row.full_path))
                .and_modify(|existing| *existing = None)
                .or_insert(Some(row.object));
        }
    }

    #[must_use]
    pub fn provenance(&self) -> &Provenance {
        &self.provenance
    }

    /// List unambiguous object paths in the supported snapshot projections.
    pub fn inventory(&self) -> impl Iterator<Item = (Kind, &str)> {
        self.objects
            .iter()
            .filter_map(|((kind, path), object)| object.as_ref().map(|_| (*kind, path.as_str())))
    }

    /// Read just the fields requested by a plan. Missing and unsupported
    /// fields remain unknown. Archive observations cannot authorise writes.
    #[must_use]
    pub fn observe(&self, id: &ObjectId, desired: &Value) -> Observation {
        let Some(fields) = desired.as_object().filter(|fields| !fields.is_empty()) else {
            return Observation::Unknown;
        };
        let Some(Some(object)) = self.objects.get(&(id.kind, id.name.clone())) else {
            return Observation::Unknown;
        };
        if !id.qualified_in_partition() {
            return Observation::Unknown;
        }
        let implicit_empty_rules = !matches!(self.provenance.format, Format::Qkview);
        let projected: Option<serde_json::Map<_, _>> = fields
            .keys()
            .map(|key| project(object, key, implicit_empty_rules).map(|value| (key.clone(), value)))
            .collect();
        projected.map_or(Observation::Unknown, |fields| Observation::Present {
            value: Value::Object(fields),
            revision: format!("archive:{}", self.provenance.sha256),
            owner: None,
            restorable: false,
        })
    }
}

impl crate::estate::ReadSource for ArchiveDriver {
    fn observe_for_preview(&self, _: &str, id: &ObjectId, desired: &Value) -> Observation {
        self.observe(id, desired)
    }
}

pub(crate) fn model_kind(object: &ModelObject) -> Option<Kind> {
    Some(match object {
        ModelObject::Rule(_) => Kind::Rule,
        ModelObject::VirtualServer(_) => Kind::Virtual,
        ModelObject::Pool(_) => Kind::Pool,
        ModelObject::GtmPool(_) => Kind::DnsPool,
        ModelObject::GtmWideip(_) => Kind::WideIp,
        _ => return None,
    })
}

pub(crate) fn project(
    object: &ModelObject,
    key: &str,
    implicit_empty_rules: bool,
) -> Option<Value> {
    match (object, key) {
        (ModelObject::Rule(rule), "apiAnonymous") if !rule.source.is_empty() => {
            Some(json!(rule.source))
        }
        (ModelObject::VirtualServer(virtual_server), "destination") => {
            let destination = virtual_server.destination.as_ref()?.to_string();
            Some(json!(Endpoint::parse(&destination).ok()?.to_string()))
        }
        (ModelObject::VirtualServer(virtual_server), "rules")
            if implicit_empty_rules || !virtual_server.rules.is_empty() =>
        {
            Some(json!(virtual_server.rules.paths()))
        }
        (ModelObject::VirtualServer(virtual_server), "pool") if !virtual_server.pool.is_empty() => {
            Some(json!(virtual_server.pool))
        }
        (ModelObject::Pool(pool), "monitor_policy") => {
            crate::managed::MonitorPolicy::parse(&pool.monitor)
                .ok()
                .map(|policy| policy.projection())
        }
        (ModelObject::Pool(pool), "members") if !pool.members.is_empty() => {
            let members = pool
                .members
                .paths()
                .iter()
                .map(|path| {
                    Endpoint::parse(path)
                        .ok()
                        .map(|endpoint| endpoint.to_string())
                })
                .collect::<Option<Vec<_>>>()?;
            Some(json!(members))
        }
        (ModelObject::GtmPool(pool), "record_type") if !pool.record_type.is_empty() => {
            Some(json!(pool.record_type))
        }
        (ModelObject::GtmWideip(wide_ip), "record_type") if !wide_ip.record_type.is_empty() => {
            Some(json!(wide_ip.record_type))
        }
        _ => None,
    }
}
