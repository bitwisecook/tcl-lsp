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

//! Advisory history used by the idle eviction pass.

use std::fs::{self, File, Metadata};
use std::io::{self, Read as _};
use std::path::Path;
use std::time::SystemTime;

use super::{digest, file_identity, write_sidecar};

const MAGIC: &[u8; 8] = b"TCLIDXU1";
const DAY: u64 = 24 * 60 * 60;
const ONE_USE: u64 = 1024;
const MAX_HEAT: u64 = 64 * ONE_USE;
const MAX_BUILD_MS: u64 = 60 * 60 * 1000;

#[derive(Default)]
struct Usage {
    last: u64,
    heat: u64,
    rebuild_ms: u64,
}

impl Usage {
    fn heat_at(&self, now: u64, half_life: u64) -> u64 {
        let age = now.saturating_sub(self.last);
        let halves = u32::try_from(age / half_life).unwrap_or(u32::MAX);
        let weight = 2 * half_life - age % half_life;
        self.heat.checked_shr(halves).unwrap_or(0) * weight / (2 * half_life)
    }
}

fn layer(path: &Path) -> &str {
    path.parent()
        .and_then(Path::file_name)
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or_default()
}

fn half_life(path: &Path) -> u64 {
    if layer(path) == "artifacts" {
        2 * DAY
    } else {
        DAY
    }
}

pub(super) fn timestamp(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn load(path: &Path, identity: u128) -> Option<Usage> {
    let path = path.with_extension("usage");
    let metadata = fs::symlink_metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() != 64 {
        return None;
    }
    let mut bytes = [0; 64];
    File::open(path).ok()?.read_exact(&mut bytes).ok()?;
    if &bytes[..8] != MAGIC
        || bytes[8..24] != identity.to_le_bytes()
        || bytes[48..] != digest(&bytes[..48]).to_le_bytes()
    {
        return None;
    }
    let read = |offset| {
        Some(u64::from_le_bytes(
            bytes.get(offset..offset + 8)?.try_into().ok()?,
        ))
    };
    Some(Usage {
        last: read(24)?,
        heat: read(32)?.min(MAX_HEAT),
        rebuild_ms: read(40)?.min(MAX_BUILD_MS),
    })
}

pub(super) fn inspect(path: &Path) -> Option<serde_json::Value> {
    let identity = file_identity(&fs::symlink_metadata(path).ok()?).ok()?;
    let usage = load(path, digest(&identity))?;
    Some(serde_json::json!({
        "lastUsedUnix": usage.last,
        "recentUses": usage.heat_at(timestamp(SystemTime::now()), half_life(path)) / ONE_USE,
        "rebuildEstimateMs": (usage.rebuild_ms != 0).then_some(usage.rebuild_ms),
    }))
}

pub(super) fn record(
    path: &Path,
    metadata: &Metadata,
    hit: bool,
    rebuild_ms: u64,
) -> io::Result<()> {
    let Ok(identity) = file_identity(metadata).map(|id| digest(&id)) else {
        return Ok(());
    };
    let now = timestamp(SystemTime::now());
    let previous = load(path, identity).unwrap_or_default();
    // Weight the newest measurement strongly, without making one busy cold
    // launch the permanent cost of a cache. Cap both signals independently.
    let rebuild_ms = match (previous.rebuild_ms, rebuild_ms.min(MAX_BUILD_MS)) {
        (old, 0) => old,
        (0, new) => new,
        (old, new) => (old * 3 + new) / 4,
    };
    let heat = previous
        .heat_at(now, half_life(path))
        .saturating_add(u64::from(hit) * ONE_USE)
        .clamp(ONE_USE, MAX_HEAT);
    let mut bytes = MAGIC.to_vec();
    bytes.extend_from_slice(&identity.to_le_bytes());
    bytes.extend_from_slice(&now.to_le_bytes());
    bytes.extend_from_slice(&heat.to_le_bytes());
    bytes.extend_from_slice(&rebuild_ms.to_le_bytes());
    bytes.extend_from_slice(&digest(&bytes).to_le_bytes());
    write_sidecar(&path.with_extension("usage"), &bytes, false)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct EvictionScore {
    pub score: u128,
    pub last_used_unix: u64,
    decayed_use_units: u64,
    units_per_use: u64,
    rebuild_ms: u64,
    estimated: bool,
    size_kib: u64,
    half_life_seconds: u64,
}

pub(super) fn eviction_score(path: &Path, metadata: &Metadata, now: u64) -> EvictionScore {
    let last_used = timestamp(
        metadata
            .modified()
            .unwrap_or(SystemTime::UNIX_EPOCH)
            .max(metadata.accessed().unwrap_or(SystemTime::UNIX_EPOCH)),
    );
    let usage = file_identity(metadata)
        .ok()
        .and_then(|identity| load(path, digest(&identity)));
    let size_kib = metadata.len().div_ceil(1024).max(1);
    let fallback_ms = match layer(path) {
        // Large workspaces require discovery and per-file compiler work.
        "ws" => 250 + size_kib.saturating_mul(2),
        "lib" => 50 + size_kib,
        // Each artifact database has redb's minimum allocation even for
        // a single hook, so byte size predicts less rebuilding work here.
        _ => 25 + size_kib / 4,
    };
    let estimated = usage.as_ref().is_none_or(|usage| usage.rebuild_ms == 0);
    let half_life_seconds = half_life(path);
    let (heat, cost, last) = usage.map_or_else(
        || {
            let observed = Usage {
                last: last_used,
                heat: ONE_USE,
                rebuild_ms: 0,
            };
            (
                observed.heat_at(now, half_life_seconds),
                fallback_ms,
                last_used,
            )
        },
        |usage| {
            let cost = if usage.rebuild_ms == 0 {
                fallback_ms
            } else {
                usage.rebuild_ms
            };
            (usage.heat_at(now, half_life_seconds), cost, usage.last)
        },
    );
    let score = u128::from(cost) * u128::from(heat) / u128::from(size_kib.isqrt().max(1));
    EvictionScore {
        score,
        last_used_unix: last,
        decayed_use_units: heat,
        units_per_use: ONE_USE,
        rebuild_ms: cost,
        estimated,
        size_kib,
        half_life_seconds,
    }
}
