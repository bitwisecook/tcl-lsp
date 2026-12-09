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

#[test]
fn saved_irule_report_gates_changes_and_rejects_invalid_baselines() {
    let directory = std::env::temp_dir().join(format!("f5-baseline-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("input.irule");
    let saved = directory.join("baseline.json");
    std::fs::write(
        &source,
        "when HTTP_REQUEST {\n set x [regexp {prefix(} test]\n}\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_f5-query"))
            .args(args)
            .output()
            .unwrap()
    };
    let path = source.to_str().unwrap();
    let baseline_path = saved.to_str().unwrap();
    let first = run(&[
        "irule",
        "lint",
        "--format",
        "json",
        "--fail-on",
        "none",
        path,
    ]);
    assert_eq!(first.status.code(), Some(0));
    std::fs::write(&saved, first.stdout).unwrap();
    let same = run(&[
        "irule",
        "lint",
        "--format",
        "json",
        "--baseline",
        baseline_path,
        path,
    ]);
    assert_eq!(
        same.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&same.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&same.stdout).unwrap();
    assert!(report["changed"].as_array().unwrap().is_empty());
    std::fs::write(
        &source,
        "\nwhen HTTP_REQUEST {\n set x [regexp {prefix(} test]\n}\n",
    )
    .unwrap();
    let moved = run(&[
        "irule",
        "lint",
        "--format",
        "json",
        "--baseline",
        baseline_path,
        "--fail-on",
        "error",
        path,
    ]);
    assert_eq!(moved.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&moved.stdout).unwrap();
    assert!(
        report["changed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["old"]["ruleId"] == "E208"
                && c["old"]["line"] == 2
                && c["new"]["line"] == 3)
    );
    std::fs::write(&saved, "{}").unwrap();
    assert_eq!(
        run(&["irule", "lint", "--baseline", baseline_path, path])
            .status
            .code(),
        Some(2)
    );
    std::fs::remove_dir_all(directory).unwrap();
}
