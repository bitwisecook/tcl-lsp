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

//! `tcl-lsp-server --tcltest`, which the editors' test panels start.

use std::process::{Command, Stdio};

use serde_json::Value;

fn runner() -> Command {
    let server = std::env::var_os("NEXTEST_BIN_EXE_tcl-lsp-server")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_tcl-lsp-server").into());
    let mut command = Command::new(server);
    command
        .args(["--tcltest", "--json", "--stop-on-eof"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn licences() -> Command {
    let server = std::env::var_os("NEXTEST_BIN_EXE_tcl-lsp-server")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_tcl-lsp-server").into());
    let mut command = Command::new(server);
    command.arg("--licences");
    command
}

#[test]
fn licences_prints_the_third_party_notices() {
    let output = licences().output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        output.stdout,
        include_bytes!("../../../../THIRD-PARTY-NOTICES.txt")
    );
}

#[test]
fn licences_ends_quietly_when_its_reader_has_enough() {
    let mut child = licences()
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn runs_the_named_test_of_a_file() {
    let Some(shell) = tcl_test_support::available_tclshs().pop() else {
        return;
    };
    let directory = std::env::temp_dir().join(format!("tcl-lsp-tcltest-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("a.test");
    std::fs::write(
        &file,
        "package require tcltest\n\
         ::tcltest::test a-1 {passes} {set x 1} 1\n\
         ::tcltest::test a-2 {fails} {pwd} 3\n\
         ::tcltest::cleanupTests\n",
    )
    .unwrap();
    let mut child = runner()
        .arg("--cwd")
        .arg(&directory)
        .arg("--tclsh")
        .arg(&shell.path)
        .args(["--name", "a-2"])
        .arg(&file)
        .spawn()
        .unwrap();
    let input = child.stdin.take();
    let output = child.wait_with_output().unwrap();
    drop(input);
    let events: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let tests: Vec<&Value> = events.iter().filter(|e| e["event"] == "test").collect();
    assert_eq!(output.status.code(), Some(1), "{events:?}");
    assert_eq!(tests.len(), 1, "{events:?}");
    assert_eq!(tests[0]["name"], "a-2");
    assert_eq!(tests[0]["line"], 3);
    assert_eq!(tests[0]["failures"][0]["expected"], "3");
    let actual = tests[0]["failures"][0]["actual"].as_str().unwrap();
    assert_eq!(
        std::fs::canonicalize(actual).unwrap(),
        std::fs::canonicalize(&directory).unwrap()
    );
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn says_why_nothing_could_run() {
    for (args, reason) in [
        (&["/no/such/file.test"][..], "/no/such/file.test"),
        (&["--no-such-option", "a.test"], "--no-such-option"),
    ] {
        let output = runner().args(args).output().unwrap();
        let error = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(2), "{error}");
        assert!(error.contains(reason), "{error}");
        assert!(output.stdout.is_empty());
    }
}
