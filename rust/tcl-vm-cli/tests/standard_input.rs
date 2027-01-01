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

//! What scripts read from `stdin`. The expectations are tclsh 8.4.20 through
//! 9.1.0's.

use std::io::{Seek as _, Write as _};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

const RELEASES: [&str; 5] = ["8.4", "8.5", "8.6", "9.0", "9.1"];

/// Run `tclvm` as `release` with `args` over `input`, from a pipe or a file.
fn run(release: &str, args: &[&str], input: &[u8], stdin: impl Into<Stdio>, piped: bool) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_tclvm"))
        .args(["--tcl-version", release])
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(stdin)
        .stdout(Stdio::piped())
        .spawn()
        .expect("run tclvm");
    if piped {
        let mut pipe = child.stdin.take().expect("a pipe");
        pipe.write_all(input).expect("writes the input");
    }
    let output = child.wait_with_output().expect("waits for tclvm");
    String::from_utf8(output.stdout)
        .expect("UTF-8")
        .replace("\r\n", "\n")
}

fn from_pipe(release: &str, args: &[&str], input: &[u8]) -> String {
    run(release, args, input, Stdio::piped(), true)
}

fn from_file(release: &str, args: &[&str], input: &[u8]) -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("tclvm-stdin-{}-{number}", std::process::id());
    let path = std::env::temp_dir().join(name);
    let mut file = std::fs::File::options()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&path)
        .expect("creates the input");
    file.write_all(input).expect("writes the input");
    file.rewind().expect("goes back to the start");
    let output = run(release, args, input, file, false);
    std::fs::remove_file(&path).expect("removes the input");
    output
}

#[test]
fn a_script_reads_lines_characters_and_the_rest() {
    let script = "puts [list [eof stdin] [gets stdin line] $line [read stdin 3]]
        fconfigure stdin -translation binary
        puts [string length [gets stdin]]
        fconfigure stdin -translation auto -encoding utf-8
        interp create child
        puts [child eval {gets stdin}]
        puts [list [read stdin] [eof stdin] [gets stdin line] $line]";
    let input = "one\r\ntwo\né\nchild\na\nb".as_bytes();
    for release in RELEASES {
        for output in [
            from_pipe(release, &["-c", script], input),
            from_file(release, &["-c", script], input),
        ] {
            let expected = "0 3 one two\n0\né\n{child\na\nb} 1 -1 {}\n";
            assert_eq!(output, expected, "{release}");
        }
    }
}

#[test]
fn a_command_on_stdin_reads_what_follows_it() {
    let input =
        b"puts [gets stdin]\ndata\nputs [read stdin 3]\nabcputs [eof stdin]\nclose stdin\nputs no";
    for release in RELEASES {
        for output in [
            from_pipe(release, &[], input),
            from_file(release, &[], input),
        ] {
            assert_eq!(output, "data\nabc\n0\n", "{release}");
        }
    }
}

#[test]
fn a_file_on_stdin_can_be_moved_and_a_pipe_cannot() {
    let script = "gets stdin
        puts [tell stdin]
        puts [catch {seek stdin 1} message]
        puts $message
        puts [gets stdin]";
    for release in RELEASES {
        let input = b"one\ntwo\n";
        assert_eq!(
            from_file(release, &["-c", script], input),
            "4\n0\n\nne\n",
            "{release}"
        );
        #[cfg(unix)]
        {
            let reason = if release < "9" { "invalid" } else { "illegal" };
            assert_eq!(
                from_pipe(release, &["-c", script], input),
                format!("-1\n1\nerror during seek on \"stdin\": {reason} seek\n\n"),
                "{release}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn a_child_gets_what_has_not_been_read() {
    let input = [b"x".repeat(4095).as_slice(), b"\nrest"].concat();
    let script = "puts [string length [gets stdin]]; puts [exec cat]";
    for release in RELEASES {
        assert_eq!(
            from_pipe(release, &["-c", script], &input),
            "4095\nrest\n",
            "{release}"
        );
    }
}
