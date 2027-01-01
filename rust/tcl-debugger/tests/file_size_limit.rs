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

//! The debugger runs the script in its own process, so it must outlive what
//! the script does.

#![cfg(unix)]

use std::process::Command;

#[test]
fn a_write_beyond_the_file_size_limit_does_not_end_the_debugger() {
    let stem = std::env::temp_dir().join(format!("tcl-debug-limit-{}", std::process::id()));
    let (script, data) = (stem.with_extension("tcl"), stem.with_extension("dat"));
    let source = format!(
        "set f [open {{{}}} w]\ncatch {{puts $f [string repeat x 200000]; flush $f}} m\n\
         set code $errorCode\nset done 1\n",
        data.display()
    );
    std::fs::write(&script, source).expect("write the script");
    let output = Command::new("sh")
        .args([
            "-c",
            "ulimit -f 64; printf 'b 4\\nc\\np code\\n' | \"$@\"",
            "sh",
        ])
        .arg(env!("CARGO_BIN_EXE_tcl-debug"))
        .arg(&script)
        .output()
        .expect("run tcl-debug");
    let _ = std::fs::remove_file(script);
    let _ = std::fs::remove_file(data);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && text.contains("code = POSIX EFBIG {file too large}"),
        "{}\n{text}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
