// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn stdin_sarif_is_written_to_file_with_named_artifact_and_precise_region() {
    let output_path = std::env::temp_dir().join(format!("f5-sarif-{}.json", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_f5-query"))
        .args([
            "irule",
            "lint",
            "--format",
            "sarif",
            "--stdin-name",
            "rule file.irule",
            "--path-prefix",
            "src",
            "-",
            "-o",
        ])
        .arg(&output_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all("when HTTP_REQUEST {\n  set x [regexp {😀(} test]\n}\n".as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.stdout.is_empty());
    let bytes = std::fs::read(&output_path).unwrap();
    std::fs::remove_file(output_path).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(report["version"], "2.1.0");
    let rows = report["runs"][0]["results"].as_array().unwrap();
    let finding = rows.iter().find(|row| row["ruleId"] == "E208").unwrap();
    let physical = &finding["locations"][0]["physicalLocation"];
    assert_eq!(physical["artifactLocation"]["uri"], "src/rule%20file.irule");
    assert_eq!(physical["region"]["startLine"], 2);
    assert_eq!(physical["region"]["startColumn"], 20);
    assert_eq!(
        physical["region"]["endColumn"].as_u64().unwrap(),
        physical["region"]["startColumn"].as_u64().unwrap() + 1
    );
}
