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
fn saved_reports_gate_only_changes_and_reject_invalid_input() {
    let directory = std::env::temp_dir().join(format!("tcl-baseline-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("input.tcl");
    let saved = directory.join("baseline.json");
    std::fs::write(&source, "puts $missing\n").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_tcl"))
            .env("XDG_CONFIG_HOME", directory.join("no-config"))
            .args(args)
            .output()
            .unwrap()
    };
    let path = source.to_str().unwrap();
    let baseline_path = saved.to_str().unwrap();
    let first = run(&["diag", "--format", "sarif", "--fail-on", "none", path]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    std::fs::write(&saved, first.stdout).unwrap();
    let same = run(&[
        "diag",
        "--baseline",
        baseline_path,
        "--format",
        "json",
        path,
    ]);
    assert_eq!(
        same.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&same.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&same.stdout).unwrap();
    assert_eq!(report["added"].as_array().unwrap().len(), 0);
    std::fs::write(&source, "\nputs $missing\n").unwrap();
    let moved = run(&[
        "lint",
        "--baseline",
        baseline_path,
        "--format",
        "json",
        "--fail-on",
        "warning",
        path,
    ]);
    assert_eq!(moved.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&moved.stdout).unwrap();
    assert_eq!(report["changed"][0]["old"]["line"], 1);
    assert_eq!(report["changed"][0]["new"]["line"], 2);
    let allowed = run(&[
        "diag",
        "--baseline",
        baseline_path,
        "--fail-on",
        "none",
        path,
    ]);
    assert_eq!(allowed.status.code(), Some(0));
    std::fs::write(&saved, "not json").unwrap();
    assert_eq!(
        run(&["diag", "--baseline", baseline_path, path])
            .status
            .code(),
        Some(2)
    );
    std::fs::remove_dir_all(directory).unwrap();
}
