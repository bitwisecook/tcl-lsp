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
fn an_imported_test_is_checked_like_tcltest_test() {
    let found = diag(
        "tcl8.6",
        "package require tcltest\nnamespace import ::tcltest::*\ntest onlyname\n",
    );
    assert_eq!(on_line(&found, "E002", 3), ["error"], "{found:?}");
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
