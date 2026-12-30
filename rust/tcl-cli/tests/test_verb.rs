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

//! `tcl test` against every C Tcl shell on this machine.

use std::io::Read as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

const TESTS: &str = "\
package require tcltest
namespace import ::tcltest::*
testConstraint testobj [llength [info commands testobj]]
test a-1 {passes} -body {puts hello; set x 1} -result 1
test a-2 {fails} -body {set x 2} -result 3
test a-3 {shell} -constraints testobj -body {testobj freeallvars} -result {}
test a-4 {setup} -setup {error no} -body {} -result {}
foreach i {1 2} {
    test loop-$i {} {set i} $i
}
test {a[5]} {
    one word
} {
    -body {error oops {} {A B}}
    -returnCodes error
    -result oops
}
cleanupTests
";

fn run(tclsh: &Path, file: &Path, args: &[&str]) -> (i32, Vec<Value>) {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["test", "--json", "--tclsh"])
        .arg(tclsh)
        .args(args)
        .arg(file)
        .output()
        .expect("tcl test runs");
    let events = String::from_utf8(output.stdout)
        .expect("UTF-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("one JSON object per line"))
        .collect();
    (output.status.code().expect("an exit code"), events)
}

fn tests(events: &[Value]) -> Vec<(&str, &str, Option<u64>)> {
    events
        .iter()
        .filter(|event| event["event"] == "test")
        .map(|test| {
            (
                test["name"].as_str().expect("a name"),
                test["status"].as_str().expect("a status"),
                test["line"].as_u64(),
            )
        })
        .collect()
}

#[test]
fn each_shell_reports_the_same_tests() {
    let dir = tempfile::tempdir().expect("a directory");
    let file = dir.path().join("a.test");
    std::fs::write(&file, TESTS).expect("the tests");
    let dead = dir.path().join("dead.test");
    std::fs::write(
        &dead,
        "package require tcltest\n::tcltest::test d-1 {} {set x 1} 1\nerror gone\n",
    )
    .expect("the tests");
    for shell in tcl_test_support::available_tclshs() {
        let shown = shell.patchlevel.as_str();
        let (code, events) = run(&shell.path, &file, &[]);
        assert_eq!(code, 1, "{shown}");
        let start = &events[0];
        assert_eq!(start["event"], "start", "{shown}");
        assert_eq!(start["version"], 1, "{shown}");
        assert_eq!(start["shell"], "tclsh", "{shown}");
        assert_eq!(start["tcl"], shown);
        let found = tests(&events);
        assert_eq!(
            found
                .iter()
                .map(|test| (test.0, test.1))
                .collect::<Vec<_>>(),
            [
                ("a-1", "passed"),
                ("a-2", "failed"),
                ("a-3", "skipped"),
                ("a-4", "failed"),
                ("loop-1", "passed"),
                ("loop-2", "passed"),
                ("a[5]", "passed"),
            ],
            "{shown}"
        );
        assert_eq!((found[0].2, found[1].2), (Some(4), Some(5)), "{shown}");
        assert_eq!((found[4].2, found[5].2), (Some(9), Some(9)), "{shown}");
        let named = |name: &str| {
            events
                .iter()
                .find(|event| event["event"] == "test" && event["name"] == name)
                .expect("the test")
        };
        assert_eq!(named("a-3")["needsShell"], "tcltest", "{shown}");
        assert_eq!(named("a-2")["failures"][0]["actual"], "2", "{shown}");
        assert_eq!(named("a-2")["failures"][0]["expected"], "3", "{shown}");
        assert_eq!(named("a-4")["failures"][0]["kind"], "setup", "{shown}");
        assert!(events.iter().any(|event| event["event"] == "output"
            && event["test"] == "a-1"
            && event["text"] == "hello"));
        let end = events.last().expect("an end");
        assert_eq!(
            (
                &end["event"],
                &end["passed"],
                &end["failed"],
                &end["skipped"]
            ),
            (&"end".into(), &4.into(), &2.into(), &1.into()),
            "{shown}"
        );

        let (code, events) = run(&shell.path, &file, &["--name", "a[5]"]);
        assert_eq!(code, 0, "{shown}");
        assert_eq!(tests(&events).len(), 1, "{shown}");

        let (code, events) = run(&shell.path, &dead, &[]);
        assert_eq!(code, 1, "{shown}");
        assert_eq!(tests(&events), [("d-1", "passed", Some(2))], "{shown}");
        let error = events
            .iter()
            .find(|event| event["event"] == "fileEnd")
            .and_then(|event| event["error"].as_str())
            .expect("an error");
        assert!(error.starts_with("gone"), "{shown}: {error}");
        assert!(error.contains("dead.test\" line 3)"), "{shown}: {error}");
    }
}

#[test]
fn a_test_sees_nothing_around_its_file() {
    let dir = tempfile::tempdir().expect("a directory");
    let file = dir.path().join("frames.test");
    std::fs::write(
        &file,
        "package require tcltest
catch {info frame} frames
catch {info frame 1} frame
puts [list seen [info level] $frames $frame [info script] $argv0]
puts [list seen [fconfigure stdout]]
::tcltest::test f-1 {} -body {
    catch {info frame} frames
    puts [list seen [info level] $frames]
} -output {} -match glob
",
    )
    .expect("the tests");
    for shell in tcl_test_support::available_tclshs() {
        let plain = Command::new(&shell.path)
            .arg(&file)
            .output()
            .expect("the shell runs");
        let plain = String::from_utf8_lossy(&plain.stdout).into_owned();
        let plain: Vec<&str> = plain.lines().filter(|l| l.starts_with("seen ")).collect();
        let (_, events) = run(&shell.path, &file, &[]);
        let seen: Vec<&str> = events
            .iter()
            .flat_map(|event| {
                let failed = event["failures"][0]["actual"].as_str();
                event["text"].as_str().or(failed).into_iter()
            })
            .flat_map(str::lines)
            .filter(|line| line.starts_with("seen "))
            .collect();
        assert_eq!(seen.len(), 3, "{}", shell.patchlevel);
        assert_eq!(seen, plain, "{}", shell.patchlevel);
    }
}

#[cfg(unix)]
#[test]
fn a_shell_named_from_here_runs_in_another_directory() {
    let Some(shell) = tcl_test_support::available_tclshs().pop() else {
        return;
    };
    let dir = tempfile::tempdir().expect("a directory");
    let (bin, work) = (dir.path().join("bin"), dir.path().join("t"));
    std::fs::create_dir(&bin).expect("bin");
    std::fs::create_dir(&work).expect("t");
    std::os::unix::fs::symlink(&shell.path, bin.join("our-tclsh")).expect("a link");
    std::fs::write(work.join("a.test"), TESTS).expect("the tests");
    for named in ["bin/our-tclsh", "./bin/our-tclsh", "our-tclsh"] {
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .current_dir(dir.path())
            .env("PATH", &bin)
            .args(["test", "--json", "--tclsh", named, "--cwd", "t"])
            .args(["--name", "a-1", "t/a.test"])
            .output()
            .expect("tcl test runs");
        let printed = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(0), "{named}: {printed}");
        assert!(
            printed.contains(r#""status":"passed""#),
            "{named}: {printed}"
        );
    }
}

#[test]
fn the_shell_stops_when_standard_input_closes() {
    let dir = tempfile::tempdir().expect("a directory");
    let file = dir.path().join("hang.test");
    std::fs::write(
        &file,
        "package require tcltest\n::tcltest::test h-1 {} {while 1 {}} {}\n",
    )
    .expect("the tests");
    let Some(shell) = tcl_test_support::available_tclshs().pop() else {
        return;
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["test", "--json", "--stop-on-eof", "--tclsh"])
        .arg(&shell.path)
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("tcl test runs");
    std::thread::sleep(Duration::from_secs(1));
    assert!(child.try_wait().expect("a status").is_none());
    let closed = Instant::now();
    drop(child.stdin.take());
    // The pipe closes once the runner and the shell have both let go of it.
    let mut rest = String::new();
    child
        .stdout
        .take()
        .expect("a pipe")
        .read_to_string(&mut rest)
        .expect("the report");
    child.wait().expect("a status");
    assert!(closed.elapsed() < Duration::from_secs(20));
}

#[test]
fn what_cannot_be_run_is_exit_code_two() {
    for args in [
        &["test", "/no/such/file.test"][..],
        &[
            "test",
            "--tclsh",
            "/no/such/shell",
            env!("CARGO_MANIFEST_PATH"),
        ],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args(args)
            .output()
            .expect("tcl test runs");
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(!output.stderr.is_empty());
    }
}
