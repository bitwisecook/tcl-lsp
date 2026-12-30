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

//! Shapes from Tcl's own suites, tcllib, tklib, tdom, itcl and jimtcl, each
//! run through `tcl diag` and held to what tclsh 8.4-9.1 or jimsh 0.76-0.84
//! does with it.

use std::process::Command;

fn diag(dialect: &str, source: &str) -> Vec<(String, String, u64)> {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .env(
            "XDG_CONFIG_HOME",
            std::env::temp_dir().join("tcl-tcltest-corpus-no-config"),
        )
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            dialect,
            "--source",
            source,
        ])
        .output()
        .unwrap();
    let sarif: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    sarif["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["ruleId"].as_str().unwrap().to_owned(),
                row["level"].as_str().unwrap_or_default().to_owned(),
                row["locations"][0]["physicalLocation"]["region"]["startLine"]
                    .as_u64()
                    .unwrap(),
            )
        })
        .collect()
}

fn on_line(found: &[(String, String, u64)], code: &str, line: u64) -> Vec<String> {
    found
        .iter()
        .filter(|(c, _, l)| c == code && *l == line)
        .map(|(_, level, _)| level.clone())
        .collect()
}

#[test]
fn a_test_that_expects_an_error_reports_its_subject_as_a_note() {
    let source = "package require tcltest\nnamespace import ::tcltest::*\n\
                  test set-1.1 {} -body {set} -returnCodes error -result {}\n\
                  test set-1.2 {} -body {set} -result {}\n";
    let found = diag("tcl8.6", source);
    assert_eq!(on_line(&found, "E002", 3), ["note"], "{found:?}");
    assert_eq!(on_line(&found, "E002", 4), ["error"], "{found:?}");
}

#[test]
fn an_imported_test_is_checked_like_tcltest_test() {
    let found = diag(
        "tcl8.6",
        "package require tcltest\nnamespace import ::tcltest::*\ntest onlyname\n",
    );
    assert_eq!(on_line(&found, "E002", 3), ["error"], "{found:?}");
}

#[test]
fn harness_commands_belong_to_the_harness_program() {
    // `testobj` is in the `tcltest` executable, never in tclsh + tcltest.
    for package in ["", "package require Tcltest\n"] {
        let source = format!("package require tcltest\n{package}testobj freeallvars\n");
        let found = diag("tcl8.6", &source);
        assert!(found.iter().any(|(c, ..)| c == "W002"), "{found:?}");
    }
}

/// `tclsh` accepts zero or one argument in every tcltest from 2.2.
#[test]
fn the_optional_argument_of_the_harness_procedures_3598() {
    for call in ["cleanupTests", "runAllTests"] {
        for (arguments, expected) in [("", 0), (" 1", 0), (" 1 2", 1)] {
            let source = format!(
                "package require tcltest\nnamespace import ::tcltest::*\n{call}{arguments}\n"
            );
            for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
                let found = diag(dialect, &source);
                assert_eq!(
                    on_line(&found, "E003", 3).len(),
                    expected,
                    "{dialect} {call}{arguments}: {found:?}"
                );
            }
        }
    }
}

/// `tclsh` passes each test whose level is a note, and fails the others.
#[test]
fn the_other_ways_a_test_asks_for_an_error_3599() {
    let tests = [
        ("-body {string length} -errorCode {TCL WRONGARGS}", "note"),
        ("-body {string length} -returnCodes {ok 1}", "note"),
        ("-body {string length} -returnCodes Error", "note"),
        ("{list [catch {string length} msg] $msg} {}", "note"),
        ("-body {catch {string length}}", "note"),
        ("-body {string length} -errorCode *", "error"),
        ("-body {string length} -returnCodes ok", "error"),
        (
            "-setup {string length} -body {} -returnCodes error",
            "error",
        ),
    ];
    let calls = tests.map(|(words, _)| format!("test a {{}} {words}\n"));
    let source = format!(
        "package require tcltest\nnamespace import ::tcltest::*\n{}catch {{string length}}\n",
        calls.concat()
    );
    let found = diag("tcl9.0", &source);
    for ((words, level), line) in tests.into_iter().zip(3..) {
        assert_eq!(on_line(&found, "E002", line), [level], "{words}: {found:?}");
    }
    assert_eq!(on_line(&found, "E002", 11), ["error"], "{found:?}");
}

#[test]
fn stray_closers_are_reported_only_where_tclsh_fails() {
    let source = "puts a}\nset x foo]\ninterp create a -safe\n}\n";
    let found = diag("tcl8.6", source);
    for line in 1..=3 {
        assert!(
            !found
                .iter()
                .any(|(c, _, l)| *l == line && c.starts_with('E')),
            "line {line}: {found:?}"
        );
    }
    assert_eq!(on_line(&found, "E102", 4), ["error"], "{found:?}");
}

#[test]
fn jim_shapes_from_its_own_suite_are_clean() {
    let source = "set fs [socket pipe]\nputs [info stacktrace]\n\
                  proc p {{a 1} c} {list $a $c}\np x\n";
    let found = diag("jim", source);
    assert!(
        !found.iter().any(|(c, ..)| c == "E002" || c == "W001"),
        "{found:?}"
    );
}

#[test]
fn a_catch_inside_a_substitution_binds_its_variable() {
    // #2117: the reporter's test body, with `test` imported by name.
    let source = "package require tcltest\nnamespace import tcltest::test\n\
                  test test1 {desc} -body {\n\
                  foreach {key f} {key1 val1 key2 val2} {\n\
                  set rc [catch {someProc} err]\n\
                  assert {$rc == 0} \"$key failed with <$err>\"\n}\n\
                  return Success\n} -result Success\n";
    let found = diag("tcl8.6", source);
    assert!(!found.iter().any(|(c, ..)| c == "W210"), "{found:?}");
}
