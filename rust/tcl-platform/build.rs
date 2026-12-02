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

//! Tabulate each vendored release library (`vendor/tcl_library/tcl<patchlevel>`)
//! from its `manifest.json`: patchlevel and revision always, and with the
//! `embedded-library` feature the bytes of every embedded file.

use std::fmt::Write as _;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/tcl_library");
    println!("cargo::rerun-if-changed={}", root.display());
    let embed = std::env::var_os("CARGO_FEATURE_EMBEDDED_LIBRARY").is_some();
    let mut releases: Vec<_> = std::fs::read_dir(&root)
        .expect("vendor/tcl_library")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.join("manifest.json").is_file())
        .collect();
    releases.sort();
    let mut out = String::from("&[\n");
    for release in releases {
        let manifest_path = release.join("manifest.json");
        println!("cargo::rerun-if-changed={}", manifest_path.display());
        let text = std::fs::read_to_string(&manifest_path).expect("a release manifest");
        let manifest: serde_json::Value = serde_json::from_str(&text).expect("manifest JSON");
        let field = |name: &str| {
            manifest[name]
                .as_str()
                .unwrap_or_else(|| panic!("{}: no {name}", manifest_path.display()))
                .to_owned()
        };
        let patchlevel = field("tcl_patchlevel");
        let revision = field("revision");
        let mut files = String::new();
        if embed {
            for entry in manifest["files"].as_array().expect("a file list") {
                if entry["embedded"].as_bool() != Some(true) {
                    continue;
                }
                let path = entry["path"].as_str().expect("a file path");
                let source = release.join(path);
                println!("cargo::rerun-if-changed={}", source.display());
                write!(
                    files,
                    "({path:?}, include_bytes!({:?}) as &[u8]),",
                    source.display().to_string()
                )
                .expect("writing to a String");
            }
        }
        writeln!(
            out,
            "Library {{ patchlevel: {patchlevel:?}, revision: {revision:?}, files: &[{files}] }},"
        )
        .expect("writing to a String");
    }
    out.push(']');
    let target = Path::new(&std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("libraries.rs");
    std::fs::write(target, out).expect("writing the library table");
}
