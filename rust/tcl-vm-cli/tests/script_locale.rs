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

//! The encoding a script is read in: a file is UTF-8 from 9.0 and in the
//! locale's encoding before, and standard input is in the locale's encoding
//! on every release (#3015). Pinned on tclsh 8.4.20 to 9.1.0.

use std::io::Write as _;
use std::process::{Command, Stdio};

const SCRIPT: &str = "puts [string length \"\u{e9}\"]\n";

fn run(release: &str, locale: &str, script: Option<&std::path::Path>) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tclvm"));
    command
        .env_remove("TCL_LIBRARY")
        .env_remove("LANG")
        .env("LC_ALL", locale)
        .args(["--tcl-version", release])
        .args(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = command.spawn().expect("run tclvm");
    let mut stdin = child.stdin.take().expect("piped standard input");
    if script.is_none() {
        stdin
            .write_all(SCRIPT.as_bytes())
            .expect("writes the script");
    }
    drop(stdin);
    let output = child.wait_with_output().expect("tclvm ends");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
fn a_script_is_read_in_the_encoding_its_release_uses() {
    let path = std::env::temp_dir().join(format!("tclvm-locale-{}.tcl", std::process::id()));
    std::fs::write(&path, SCRIPT).expect("writes the script");
    for (release, file_in_c) in [
        ("8.4", "2"),
        ("8.5", "2"),
        ("8.6", "2"),
        ("9.0", "1"),
        ("9.1", "1"),
    ] {
        assert_eq!(run(release, "C", Some(&path)), file_in_c, "{release} file");
        assert_eq!(run(release, "C", None), "2", "{release} standard input");
        assert_eq!(run(release, "C.UTF-8", Some(&path)), "1", "{release} file");
        assert_eq!(
            run(release, "C.UTF-8", None),
            "1",
            "{release} standard input"
        );
    }
    let _ = std::fs::remove_file(&path);
}
