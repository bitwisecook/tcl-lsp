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

//! Offline release and traffic allocation preview.

use std::{
    fs::File,
    io::{self, BufReader, Write},
    path::Path,
};

use anyhow::Context;
use serde_json::json;
use tcl_bigip_rest::application::Release;

pub(crate) fn run(path: &Path) -> anyhow::Result<u8> {
    let file = File::open(path)
        .with_context(|| format!("opening application manifest {}", path.display()))?;
    let release: Release =
        serde_json::from_reader(BufReader::new(file)).context("decoding application manifest")?;
    let application = release.topology.application.clone();
    let blue = release.blue_revision.clone();
    let green = release.green_revision.clone();
    let stages: Vec<_> = release.plan()?.into_iter().map(|stage| {
        let steps: Vec<_> = stage.estate.steps().iter().map(|step| {
            json!({"id": step.object.id, "requires": step.object.requires, "activation": step.activation})
        }).collect();
        json!({
            "stage": stage.number,
            "promotion": stage.promotion,
            "estate_revision": stage.estate.revision(),
            "allocations": stage.allocations,
            "steps": steps,
        })
    }).collect();
    let mut stdout = io::stdout().lock();
    serde_json::to_writer_pretty(
        &mut stdout,
        &json!({
            "application": application,
            "blue_revision": blue,
            "green_revision": green,
            "stages": stages,
        }),
    )?;
    writeln!(stdout)?;
    Ok(0)
}
