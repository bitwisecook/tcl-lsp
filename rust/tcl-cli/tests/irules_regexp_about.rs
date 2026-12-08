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

use std::process::Command;

fn about_arity_findings(dialect: &str) -> Vec<String> {
    let source = "regexp -about {abc}\nregexp -about {abc} subject\n";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--json", "--dialect", dialect, "--source", source])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|item| item["code"] == "W152")
        .map(|item| item["message"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn regexp_about_subject_requirement_is_f5_only() {
    let irules = about_arity_findings("f5-irules");
    assert_eq!(irules.len(), 1, "{irules:?}");
    assert!(
        irules[0].contains("regexp -about requires a subject"),
        "{irules:?}"
    );

    let stock = about_arity_findings("tcl9.0");
    assert!(
        stock.is_empty(),
        "stock Tcl accepts subject-free regexp -about: {stock:?}"
    );
}
