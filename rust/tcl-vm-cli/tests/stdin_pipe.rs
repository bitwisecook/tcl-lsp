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

//! Differential tests: `tclvm` against the reference `tclsh` with standard
//! input fed through a pipe — `gets`/`read`/`eof` on `stdin`, a script read
//! from stdin that itself reads stdin, and read-only `open |cmd` pipelines.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tcl_dialect::TclVersion;

fn run(program: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn interpreter");
    let mut stdin = child.stdin.take().expect("piped stdin");
    stdin.write_all(input).expect("feed stdin");
    drop(stdin);
    child.wait_with_output().expect("interpreter finishes")
}

/// `CHILDSTATUS <pid> <status>` carries a pid that differs run to run.
fn normalise(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    let mut rest = &*text;
    while let Some(at) = rest.find("CHILDSTATUS ") {
        let (head, tail) = rest.split_at(at + "CHILDSTATUS ".len());
        out.push_str(head);
        out.push_str("PID");
        rest = tail.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out.push_str(rest);
    out
}

/// Run `script` under every available reference `tclsh` and the matching
/// `tclvm --tcl-version`, both reading `input` on stdin. `as_file` passes the
/// script as a file argument; otherwise the script itself arrives on stdin,
/// ahead of `input`.
fn assert_matches_tclsh(name: &str, script: &str, input: &[u8], as_file: bool) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(format!("stdin_pipe_{name}.tcl"));
    std::fs::write(&path, script).expect("write script");
    let path_arg = path.to_str().expect("utf-8 temp path");
    let fed: Vec<u8> = if as_file {
        input.to_vec()
    } else {
        [script.as_bytes(), input].concat()
    };
    for &version in &TclVersion::ALL {
        let Some(tclsh) = tcl_test_support::witness_tclsh(version) else {
            continue;
        };
        let release = version.version_string();
        let tclsh_args: &[&str] = if as_file { &[path_arg] } else { &[] };
        let vm_args: Vec<&str> = ["--tcl-version", release]
            .into_iter()
            .chain(as_file.then_some(path_arg))
            .collect();
        let want = run(&tclsh.path, tclsh_args, &fed);
        let got = run(Path::new(env!("CARGO_BIN_EXE_tclvm")), &vm_args, &fed);
        assert_eq!(
            (
                normalise(&got.stdout),
                normalise(&got.stderr),
                got.status.code()
            ),
            (
                normalise(&want.stdout),
                normalise(&want.stderr),
                want.status.code()
            ),
            "{name} under Tcl {release}"
        );
    }
}

#[test]
fn gets_reads_a_piped_line() {
    assert_matches_tclsh(
        "gets_var",
        "puts [gets stdin line]; puts $line\n",
        b"hello\n",
        true,
    );
}

#[test]
fn gets_and_read_track_eof_as_c_does() {
    let script = "set r {}\n\
        lappend r [eof stdin] [read stdin 3] [eof stdin] [gets stdin] [eof stdin]\n\
        lappend r [gets stdin l] $l [eof stdin] [gets stdin l] [eof stdin]\n\
        lappend r [read stdin] [eof stdin]\n\
        puts $r\n";
    for (name, input) in [
        ("eof_partial", &b"abcdef\nxy"[..]),
        ("eof_lines", b"one\ntwo\nthree\n"),
        ("eof_empty", b""),
    ] {
        assert_matches_tclsh(name, script, input, true);
    }
}

#[test]
fn read_drains_a_large_pipe() {
    let input = (1..=5_000).fold(String::new(), |mut input, n| {
        let _ = writeln!(input, "{n}");
        input
    });
    assert_matches_tclsh(
        "read_large",
        "set n 0; while {[gets stdin l] >= 0} {incr n $l}; puts $n\n\
         puts [string length [read stdin]]\n",
        input.as_bytes(),
        true,
    );
    assert_matches_tclsh(
        "read_all",
        "set d [read stdin]; puts [string length $d]; puts [eof stdin]\n",
        input.as_bytes(),
        true,
    );
}

#[test]
fn a_script_read_from_stdin_shares_the_stream_with_gets() {
    assert_matches_tclsh(
        "script_on_stdin",
        "gets stdin x\nhello world\nputs \"got: $x\"\nputs -nonewline [read stdin]\n",
        b"rest\nof it\n",
        false,
    );
}

#[test]
fn read_only_pipelines_read_and_report_on_close() {
    let script = r#"set f [open "|printf {a\nb}"]
puts [list [gets $f] [eof $f] [gets $f] [eof $f] [gets $f] [eof $f]]
close $f
set f [open {|sh -c {echo out; exit 2}}]
puts [read $f]
puts [list [catch {close $f} m] $m $::errorCode]
set f [open {|sh -c {echo out; echo err >&2; exit 3}}]
puts [gets $f]
puts [list [catch {close $f} m] $m $::errorCode]
set f [open {|sh -c {echo e >&2}}]
puts [list [catch {close $f} m] $m $::errorCode]
set f [open |cat]
puts -nonewline [read $f]
close $f
puts [list [catch {open |no_such_command_tcl_lsp} m] $m]
"#;
    assert_matches_tclsh("pipeline", script, b"inherited stdin\n", true);
}
