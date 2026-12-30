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

//! `${name}` reads the same variable as `$name`, so a sink reports both.

use std::process::Command;

fn codes(source: &str, dialect: &str) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--json", "--enable", "IRULE3003", "--dialect"])
        .args([dialect, "--source", source])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let mut codes: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter_map(|item| item["code"].as_str())
        .filter(|code| code.starts_with("T1") || code.starts_with("IRULE300"))
        .map(str::to_owned)
        .collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

#[test]
fn a_braced_variable_reaches_the_same_tcl_sinks() {
    for sink in ["eval", "exec", "exec ls --", "puts", "socket", "open"] {
        for name in ["s", "a(x)"] {
            let source = |read: &str| format!("set {name} [gets stdin]\n{sink} {read}\n");
            let plain = codes(&source(&format!("${name}")), "tcl8.6");
            let braced = codes(&source(&format!("${{{name}}}")), "tcl8.6");
            assert_eq!(plain, braced, "{sink} {name}");
        }
    }
    assert_eq!(codes("set s [gets stdin]\neval ${s}\n", "tcl8.6"), ["T100"]);
}

#[test]
fn a_braced_variable_reaches_the_same_irules_sinks() {
    for (sink, code) in [
        ("HTTP::respond 200 content", "IRULE3001"),
        ("HTTP::header insert X-Path", "IRULE3002"),
        ("log local0.", "IRULE3003"),
        ("HTTP::redirect", "IRULE3004"),
    ] {
        for read in ["$s", "${s}", "\"${s}\""] {
            let source = format!(
                "when HTTP_REQUEST {{\n set s [HTTP::header value X-Next]\n {sink} {read}\n}}"
            );
            let found = codes(&source, "f5-irules");
            assert!(
                found.iter().any(|found| found == code),
                "{source}\n{found:?}"
            );
        }
    }
}

#[test]
fn a_braced_read_of_a_clean_value_stays_quiet() {
    for sink in ["eval", "exec", "puts"] {
        let source = format!("set s constant\n{sink} ${{s}}\n");
        assert!(codes(&source, "tcl8.6").is_empty(), "{source}");
    }
    let handler = "when HTTP_REQUEST {\n set s constant\n HTTP::respond 200 content ${s}\n}";
    assert!(codes(handler, "f5-irules").is_empty());
}

/// A procedure of a rule reads its own constant, whether or not an event
/// calls it.
#[test]
fn a_constant_of_an_irules_procedure_is_clean() {
    let procedure = "proc p {} {\n    set a 1\n    set b \"x$a\"\n    log local0. $b\n}\n";
    for source in [
        procedure.to_owned(),
        format!("{procedure}when HTTP_REQUEST {{ call p }}\n"),
    ] {
        assert!(codes(&source, "f5-irules").is_empty(), "{source}");
    }
}
