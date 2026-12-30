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

//! #2758: what the host decides, compared with the C Tcl 9.1 of that host:
//! names whose case does not count, long paths, file identity, the programs
//! that `exec` finds, and the Windows registry.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use tcl_dialect::TclVersion;
use tcl_test_support::witness_tclsh;

/// A fresh directory, two levels deep, so that a script can look at `..`.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("tcl-host-{name}-{}", std::process::id()));
        std::fs::create_dir_all(root.join("w").join("d")).expect("make the directory");
        Self(root)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The lines `interpreter` prints for the script. Each run has the same path,
/// because an answer may hold it.
fn lines(interpreter: &mut Command, name: &str, script: &str) -> Vec<String> {
    let place = Place::new(name);
    let file = place.0.join("script.tcl");
    std::fs::write(&file, script).expect("write the script");
    let output = interpreter
        .arg(&file)
        .current_dir(place.0.join("w").join("d"))
        .env_remove("TCL_LIBRARY")
        .env_remove("TCLLIBPATH")
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .expect("run the interpreter");
    assert!(
        output.status.success(),
        "{name}: {interpreter:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().map(str::to_owned).collect()
}

fn compare(name: &str, script: &str) {
    let Some(tclsh) = witness_tclsh(TclVersion::V9_1) else {
        return;
    };
    let expected = lines(&mut Command::new(&tclsh.path), name, script);
    let actual = lines(
        Command::new(env!("CARGO_BIN_EXE_tclvm")).args(["--tcl-version", "9.1"]),
        name,
        script,
    );
    let differing: Vec<_> = expected
        .iter()
        .zip(&actual)
        .filter(|(expected, actual)| expected != actual)
        .map(|(expected, actual)| format!("tclsh: {expected}\ntclvm: {actual}"))
        .collect();
    assert!(differing.is_empty(), "{name}:\n{}", differing.join("\n"));
    assert_eq!(expected.len(), actual.len(), "{name}: number of lines");
    assert!(!expected.is_empty(), "{name}: tclsh printed nothing");
}

#[test]
fn names_match_the_host_tclsh() {
    compare("names", include_str!("data/host_system/names.tcl"));
}

#[test]
fn files_match_the_host_tclsh() {
    compare("files", include_str!("data/host_system/files.tcl"));
}

#[test]
fn programs_match_the_host_tclsh() {
    compare("programs", include_str!("data/host_system/programs.tcl"));
}

#[cfg(windows)]
#[test]
fn registry_matches_the_host_tclsh() {
    compare("registry", include_str!("data/host_system/registry.tcl"));
}
