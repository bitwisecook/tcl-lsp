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
fn config_datagroup_advice_is_ranged_and_respects_suppression() {
    let file = std::env::temp_dir().join(format!("f5-uri-group-{}.conf", std::process::id()));
    let source = "#TMSH-VERSION: 21.1.0.1\nltm data-group internal /Common/routes {\n type string\n records {\n  /api/ { data app }\n }\n}\n# café\nltm rule /Common/router {\n when HTTP_REQUEST {\n  if {[class match [HTTP::uri] starts_with /Common/routes]} { return }\n  if {[lsearch -exact [class names /Common/routes] [HTTP::path]] >= 0} { return }\n }\n}\n";
    let run = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_f5-query"))
            .args(["irule", "lint", "--format", "json", "--fail-on", "none"])
            .args(extra)
            .arg(&file)
            .output()
            .unwrap()
    };
    std::fs::write(&file, source).unwrap();
    let output = run(&[]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let finding = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["ruleId"] == "IRULE3103")
        .unwrap();
    assert_eq!(finding["fullPath"], "/Common/router");
    assert_eq!(finding["line"], 11);
    assert_eq!(
        finding["endColumn"].as_u64().unwrap() - finding["column"].as_u64().unwrap(),
        "[HTTP::uri]".len() as u64
    );
    assert!(finding["message"].as_str().unwrap().contains("origin-form"));
    let enumeration = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["ruleId"] == "BIGIP6045")
        .unwrap();
    assert_eq!(enumeration["fullPath"], "/Common/router");
    assert_eq!(enumeration["line"], 12);
    assert_eq!(
        enumeration["endColumn"].as_u64().unwrap() - enumeration["column"].as_u64().unwrap(),
        "class names /Common/routes".len() as u64
    );
    let disabled = run(&["--disable", "IRULE3103", "--disable", "BIGIP6045"]);
    let report: serde_json::Value = serde_json::from_slice(&disabled.stdout).unwrap();
    assert!(
        !report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["ruleId"] == "IRULE3103" || row["ruleId"] == "BIGIP6045")
    );
    let suppressed_source = source.replace("  if {[class", "  # noqa: IRULE3103\n  if {[class");
    std::fs::write(&file, suppressed_source).unwrap();
    let suppressed = run(&["--show-suppressed"]);
    let report: serde_json::Value = serde_json::from_slice(&suppressed.stdout).unwrap();
    assert!(
        !report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["ruleId"] == "IRULE3103")
    );
    assert!(
        report["suppressed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["ruleId"] == "IRULE3103" && row["reason"] == "inline-directive")
    );
    let bypass = run(&["--ignore-source-suppressions"]);
    let report: serde_json::Value = serde_json::from_slice(&bypass.stdout).unwrap();
    assert!(
        report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["ruleId"] == "IRULE3103")
    );
    std::fs::remove_file(file).unwrap();
}

#[test]
fn config_header_release_controls_normalized_uri_advice() {
    let file = std::env::temp_dir().join(format!("f5-uri-release-{}.conf", std::process::id()));
    for (version, expected) in [("12.0.0", 0), ("12.1.0", 2)] {
        let source = format!(
            "#TMSH-VERSION: {version}\nltm rule /Common/router {{\n when HTTP_REQUEST {{\n  set whole [URI::query [HTTP::path -normalized]]\n  set named [URI::query [HTTP::path -normalized] mode]\n }}\n}}\n"
        );
        std::fs::write(&file, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_f5-query"))
            .args(["irule", "lint", "--format", "json", "--fail-on", "none"])
            .arg(&file)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let found = report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["ruleId"] == "IRULE3103")
            .count();
        assert_eq!(found, expected, "{version}: {report}");
    }
    std::fs::remove_file(file).unwrap();
}
