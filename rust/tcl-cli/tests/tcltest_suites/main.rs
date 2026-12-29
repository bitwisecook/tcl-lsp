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

//! `tcl diag` on tcltest code, held to what real Tcl does with it: small
//! programs for each rule of tcltest, and the test files of Tcl and Tcllib.
//! Both keep today's faults in a table that a fix has to shorten.

mod programs;
mod suite_reports;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Report {
    file: PathBuf,
    line: usize,
    code: String,
    severity: String,
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// A new empty directory, removed when dropped.
struct ScratchDirectory(PathBuf);

impl ScratchDirectory {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "tcltest-suites-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every diagnostic of the built `tcl` for `files`, read as Tcl `release`.
fn diag(release: &str, files: &[PathBuf]) -> Vec<Report> {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .env(
            "XDG_CONFIG_HOME",
            std::env::temp_dir().join("tcltest-suites-no-config"),
        )
        .args(["diag", "--json", "--fail-on", "none", "--dialect"])
        .arg(format!("tcl{release}"))
        .args(files)
        .output()
        .expect("spawn tcl");
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let parsed = parsed.as_array().expect("one entry per file");
    assert_eq!(parsed.len(), files.len(), "every file is analysed");
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    parsed
        .iter()
        .flat_map(|entry| {
            let file = PathBuf::from(text(&entry["file"]));
            entry["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |row| Report {
                    file: file.clone(),
                    line: usize::try_from(row["line"].as_u64().unwrap()).unwrap(),
                    code: text(&row["code"]),
                    severity: text(&row["severity"]),
                })
        })
        .collect()
}

/// The tab-separated rows of a table, without its comment lines.
fn rows(table: &str) -> impl Iterator<Item = Vec<&str>> {
    table
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| line.split('\t').collect())
}
