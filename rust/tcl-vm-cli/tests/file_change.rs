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

//! `file delete` and `file mkdir` on a real directory.

#![cfg(unix)]

use std::process::Command;

/// #3518: a directory that holds entries stays without `-force`, and a word
/// that is no option is refused. Measured on tclsh 8.4.20 to 9.1.0.
#[test]
fn deleting_and_making_directories_match_tclsh() {
    for (version, expected) in [
        (
            "8.4",
            include_str!("../../tcl-vm/tests/data/file_change.8.5.expect"),
        ),
        (
            "8.5",
            include_str!("../../tcl-vm/tests/data/file_change.8.5.expect"),
        ),
        (
            "8.6",
            include_str!("../../tcl-vm/tests/data/file_change.8.6.expect"),
        ),
        (
            "9.0",
            include_str!("../../tcl-vm/tests/data/file_change.9.0.expect"),
        ),
        (
            "9.1",
            include_str!("../../tcl-vm/tests/data/file_change.9.0.expect"),
        ),
    ] {
        let directory =
            std::env::temp_dir().join(format!("tclvm-file-{}-{version}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        std::os::unix::fs::symlink("full", directory.join("link")).unwrap();
        std::os::unix::fs::symlink("nowhere", directory.join("dangling")).unwrap();
        let script = format!(
            "set d {{{}}}\nputs [eval {{\n{}}}]\nfile delete -force $d",
            directory.display(),
            include_str!("../../tcl-vm/tests/data/file_change.tcl")
        );
        let output = Command::new(env!("CARGO_BIN_EXE_tclvm"))
            .env_remove("TCL_LIBRARY")
            .args(["--tcl-version", version, "-c", &script])
            .output()
            .expect("run tclvm");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{version}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!directory.exists(), "{version}: left {directory:?}");
    }
}
