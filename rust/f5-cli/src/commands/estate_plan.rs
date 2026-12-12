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

use anyhow::{Context, anyhow, bail};

use serde::Deserialize;
use serde_json::json;
use tcl_bigip_io::PassphraseOptions;
use tcl_bigip_rest::{
    archive::{ArchiveDriver, Format},
    estate::{Manifest, Plan},
    lifecycle::{ObjectId, Observation},
    managed::ReadDriver,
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

pub(crate) fn run(path: &Path, archive: &[String]) -> anyhow::Result<u8> {
    let file =
        File::open(path).with_context(|| format!("opening estate manifest {}", path.display()))?;
    let input: Input =
        serde_json::from_reader(BufReader::new(file)).context("decoding estate manifest")?;
    let archives = load_archives(&input.manifest, archive)?;
    let plan = Plan::build(input.manifest)?;
    let mut observed = BTreeMap::new();
    for entry in input.observed {
        if observed.insert(entry.id, entry.observation).is_some() {
            bail!("duplicate estate observation");
        }
    }
    let bound_sources = archives
        .iter()
        .map(|(writer, source)| (writer.clone(), source as &dyn ReadDriver))
        .collect();
    for (id, observation) in plan.inspect(&bound_sources) {
        if observed.insert(id, observation?).is_some() {
            bail!("estate observations overlap with an explicitly bound archive");
        }
    }
    let mut stdout = io::stdout().lock();
    let preview = plan.preview(&observed);
    if archives.is_empty() {
        serde_json::to_writer_pretty(&mut stdout, &preview)?;
    } else {
        let sources: BTreeMap<_, _> = archives
            .iter()
            .map(|(writer, source)| (writer, source.provenance()))
            .collect();
        serde_json::to_writer_pretty(
            &mut stdout,
            &json!({
                "archive_sources": sources,
                "archive_access": "read_only",
                "steps": preview,
            }),
        )?;
    }
    writeln!(stdout)?;
    Ok(0)
}

fn load_archives(
    manifest: &Manifest,
    inputs: &[String],
) -> anyhow::Result<BTreeMap<String, ArchiveDriver>> {
    let mut archives = BTreeMap::new();
    let options = PassphraseOptions {
        allow_prompt: false,
        ..PassphraseOptions::default()
    };
    for input in inputs {
        let (writer, spec) = input
            .split_once('=')
            .ok_or_else(|| anyhow!("expected WRITER=FORMAT:PATH"))?;
        if !manifest
            .authorities
            .values()
            .any(|authority| authority.writer == writer)
        {
            bail!("archive writer {writer:?} is not designated by the manifest");
        }
        if archives.contains_key(writer) {
            bail!("duplicate archive for writer {writer:?}");
        }
        let (format, path) = spec
            .split_once(':')
            .ok_or_else(|| anyhow!("expected FORMAT:PATH"))?;
        let format = match format {
            "scf" => Format::Scf,
            "ucs" => Format::Ucs,
            "qkview" => Format::Qkview,
            _ => bail!("unsupported archive format {format:?}"),
        };
        let driver = ArchiveDriver::open(Path::new(path), format, &options)
            .with_context(|| format!("opening archive for writer {writer:?}"))?;
        archives.insert(writer.to_owned(), driver);
    }
    Ok(archives)
}
