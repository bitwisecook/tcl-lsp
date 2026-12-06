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

//! Cache package discovery and candidate inventory together with their inputs.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::probes::{Dependencies, ProbeStore};
use crate::{PackageResolver, vfs::SourceStore};

pub(super) use tcl_lsp_core::workspace_index::persistence::PACKAGE_DISCOVERY as KEY;

#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    context: u128,
    resolver: PackageResolver,
    files: Vec<PathBuf>,
    inputs: Dependencies,
}

impl Snapshot {
    pub(super) fn capture(
        context: u128,
        resolver: &PackageResolver,
        files: &[PathBuf],
        recorder: ProbeStore<'_>,
    ) -> Option<Self> {
        Some(Self {
            context,
            resolver: resolver.clone(),
            files: files.to_vec(),
            inputs: recorder.into_dependencies()?,
        })
    }

    pub(super) fn restore(
        bytes: &[u8],
        context: u128,
        store: &dyn SourceStore,
    ) -> Option<(PackageResolver, Vec<PathBuf>)> {
        let saved: Self = serde_json::from_slice(bytes).ok()?;
        (saved.context == context && saved.inputs.matches(store))
            .then_some((saved.resolver, saved.files))
    }

    pub(super) fn encode(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(self).ok()
    }
}
