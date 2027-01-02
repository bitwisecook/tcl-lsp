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
//! The words of the command line as a script sees them. The expectations are
//! tclsh 8.4.20 through 9.1.0's.
#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::process::Command;

const CODES: &str = r#"set all {}
foreach word $argv {
    set codes {}
    foreach char [split $word ""] {
        scan $char %c code
        lappend codes [format %x $code]
    }
    lappend all $codes
}
puts $all
"#;
const WORDS: [&[u8]; 4] = [b"\xe9", b"a\xc3\xa9b", b"\x80\xff", b"\xed\xa0\x80"];

fn run(script: &OsStr, release: &str, locale: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_tclvm"))
        .args(["--tcl-version", release])
        .arg(script)
        .args(WORDS.map(OsStr::from_bytes))
        .env("LC_ALL", locale)
        .output()
        .expect("run tclvm");
    assert!(output.status.success(), "{release} {locale}: {output:?}");
    String::from_utf8(output.stdout).expect("ASCII")
}

#[test]
fn words_are_read_in_the_system_encoding_whatever_their_bytes() {
    let dir = std::env::temp_dir().join(format!("tclvm-arguments-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("creates the scratch directory");
    let script = dir.join(OsStr::from_bytes(b"codes-\xe9.tcl"));
    // macOS has no such file name.
    let script = if std::fs::write(&script, CODES).is_ok() {
        script
    } else {
        let plain = dir.join("codes.tcl");
        std::fs::write(&plain, CODES).expect("writes the script");
        plain
    };
    for release in ["8.4", "8.5", "8.6", "9.0", "9.1"] {
        let high = if release < "9" { "80 ff" } else { "20ac ff" };
        assert_eq!(
            run(script.as_os_str(), release, "C.UTF-8"),
            format!("e9 {{61 e9 62}} {{{high}}} d800\n"),
            "{release}"
        );
        #[cfg(target_os = "linux")]
        assert_eq!(
            run(script.as_os_str(), release, "C"),
            "e9 {61 c3 a9 62} {80 ff} {ed a0 80}\n",
            "{release}"
        );
    }
    std::fs::remove_dir_all(&dir).expect("removes the scratch directory");
}
