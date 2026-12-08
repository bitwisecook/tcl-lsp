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

//! Offline estate preview for the CLI.

use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, BufReader, Write},
    path::Path,
};

use anyhow::{Context, bail};

use serde::Deserialize;
use tcl_bigip_rest::{
    estate::{Manifest, Plan},
    lifecycle::{ObjectId, Observation},
};

#[derive(Deserialize)]
struct Input {
    manifest: Manifest,
    #[serde(default)]
    observed: Vec<Observed>,
}

#[derive(Deserialize)]
struct Observed {
    id: ObjectId,
    observation: Observation,
}

pub(crate) fn run(path: &Path) -> anyhow::Result<u8> {
    let file =
        File::open(path).with_context(|| format!("opening estate manifest {}", path.display()))?;
    let input: Input =
        serde_json::from_reader(BufReader::new(file)).context("decoding estate manifest")?;
    let plan = Plan::build(input.manifest)?;
    let mut observed = BTreeMap::new();
    for entry in input.observed {
        if observed.insert(entry.id, entry.observation).is_some() {
            bail!("duplicate estate observation");
        }
    }
    let mut stdout = io::stdout().lock();
    serde_json::to_writer_pretty(&mut stdout, &plan.preview(&observed))?;
    writeln!(stdout)?;
    Ok(0)
}
