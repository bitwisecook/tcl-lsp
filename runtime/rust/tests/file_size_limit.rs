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

//! A program that lets oversized writes fail gets Tcl's error for them.

#![cfg(unix)]

use std::process::Command;

use tcl_runtime::interp::{Code, Interp};

const CHILD: &str = "TCL_RUNTIME_SIZE_LIMIT_FILE";

/// The limit holds for a whole process, so the test runs itself again below it.
#[test]
fn a_write_beyond_the_file_size_limit_is_an_error() {
    if let Ok(path) = std::env::var(CHILD) {
        tcl_host_native::report_oversized_writes().expect("catch the signal");
        let mut interp = Interp::new();
        let script = format!("set f [open {{{path}}} w]; set f");
        assert_eq!(interp.eval_str(script.as_bytes()), Code::Ok);
        let channel = String::from_utf8(interp.result_bytes()).expect("a channel name");
        let write = b"puts $f [string repeat x 200000]; flush $f";
        assert_eq!(interp.eval_str(write), Code::Error);
        let message = format!("error writing \"{channel}\": file too large");
        assert_eq!(interp.result_bytes(), message.as_bytes());
        assert_eq!(interp.eval_str(b"set errorCode"), Code::Ok);
        assert_eq!(interp.result_bytes(), b"POSIX EFBIG {file too large}");
        return;
    }
    let path = std::env::temp_dir().join(format!("tcl-size-limit-{}", std::process::id()));
    let output = Command::new("sh")
        .args(["-c", "ulimit -f 64; exec \"$@\"", "sh"])
        .arg(std::env::current_exe().expect("this test"))
        .args(["--exact", "a_write_beyond_the_file_size_limit_is_an_error"])
        .env(CHILD, &path)
        .output()
        .expect("run the test again");
    let _ = std::fs::remove_file(path);
    assert!(
        output.status.success(),
        "{}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
