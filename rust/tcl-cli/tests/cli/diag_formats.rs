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

//! `tcl diag` and `tcl lint` as a CI step: SARIF output (#2717), exit
//! thresholds, extensions and suppression controls (#2718), and baselines
//! (#2719).

use super::*;
use serde_json::Value;

fn diag(args: &[&str]) -> Output {
    tcl().arg("diag").args(args).reused_output().unwrap()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)))
}

fn diag_stdin(args: &[&str], input: &str) -> Output {
    use std::io::Write as _;
    let mut child = tcl()
        .arg("diag")
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn sarif_results(report: &Value) -> &[Value] {
    report["runs"][0]["results"].as_array().unwrap()
}

fn region(result: &Value) -> [u64; 4] {
    let region = &result["locations"][0]["physicalLocation"]["region"];
    ["startLine", "startColumn", "endLine", "endColumn"].map(|key| region[key].as_u64().unwrap())
}

#[test]
fn sarif_reports_stdin_under_its_given_name_with_suppressions() {
    let output = diag_stdin(
        &[
            "--format",
            "sarif",
            "--show-suppressed",
            "--stdin-name",
            "source file.tcl",
            "--path-prefix",
            "project",
            "-",
        ],
        "# tcl-lsp: disable=W100\nset n 1\nset m [expr $n+1]\n# noqa: W210\nputs $y\n",
    );
    let report = json(&output);
    assert_eq!(report["version"], "2.1.0");
    assert_eq!(report["runs"][0]["columnKind"], "utf16CodeUnits");
    let find = |code: &str| {
        sarif_results(&report)
            .iter()
            .find(|row| row["ruleId"] == code)
            .unwrap_or_else(|| panic!("no {code}: {report}"))
    };
    let inline = find("W210");
    assert_eq!(inline["suppressions"][0]["kind"], "inSource");
    assert_eq!(
        inline["suppressions"][0]["justification"],
        "inline-directive"
    );
    assert_eq!(
        inline["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "project/source%20file.tcl"
    );
    assert_eq!(region(inline), [5, 6, 5, 8]);
    // A finding the file directive turns off is computed for the report.
    let file = find("W100");
    assert_eq!(file["suppressions"][0]["justification"], "file-directive");
    assert_eq!(region(file)[0], 3);
}

#[test]
fn sarif_marks_a_layer_suppression_as_external() {
    let report = json(&diag(&[
        "--format",
        "sarif",
        "--show-suppressed",
        "--disable",
        "W210",
        "--source",
        "puts $y",
    ]));
    let [row] = sarif_results(&report) else {
        panic!("{report}");
    };
    assert_eq!(row["ruleId"], "W210");
    assert_eq!(row["suppressions"][0]["kind"], "external");
    assert_eq!(
        row["suppressions"][0]["justification"],
        "disabled:invocation"
    );
}

#[test]
fn sarif_columns_count_utf16_units_with_an_exclusive_end() {
    let report = json(&diag(&["--format", "sarif", "--source", "puts 😀$y"]));
    let row = sarif_results(&report)
        .iter()
        .find(|row| row["ruleId"] == "W210")
        .unwrap_or_else(|| panic!("{report}"));
    assert_eq!(region(row), [1, 8, 1, 10]);
}

#[test]
fn format_json_and_text_match_the_older_spellings() {
    let source = ["--source", "puts $y"];
    let run = |extra: &[&str]| diag(&[extra, &source[..]].concat()).stdout;
    assert_eq!(run(&["--format", "json"]), run(&["--json"]));
    assert_eq!(run(&["--format", "text"]), run(&[]));
    let both = diag(&["--format", "sarif", "--json", "--source", "puts $y"]);
    assert_eq!(both.status.code(), Some(2));
}

#[test]
fn a_saved_report_gates_only_changes() {
    let scratch = Scratch::new("diag-baseline");
    let source = scratch.write("input.tcl", "puts $missing\n");
    let path = source.to_str().unwrap();
    for format in ["sarif", "json"] {
        scratch.write("input.tcl", "puts $missing\n");
        let first = diag(&["--format", format, "--fail-on", "none", path]);
        assert!(first.status.success(), "{first:?}");
        let saved = scratch.write_bytes("baseline.json", &first.stdout);
        let saved = saved.to_str().unwrap();
        let compare = |extra: &[&str]| {
            diag(&[&["--baseline", saved, "--format", "json", path], extra].concat())
        };

        let same = compare(&[]);
        assert_eq!(same.status.code(), Some(0), "{format}: {same:?}");
        for key in ["added", "resolved", "changed"] {
            assert_eq!(json(&same)[key], serde_json::json!([]), "{format} {key}");
        }

        scratch.write("input.tcl", "\nputs $missing\n");
        let moved = compare(&[]);
        assert_eq!(moved.status.code(), Some(1), "{format}: {moved:?}");
        let report = json(&moved);
        assert_eq!(report["changed"][0]["old"]["line"], 1, "{format}");
        assert_eq!(report["changed"][0]["new"]["line"], 2, "{format}");
        assert!(compare(&["--fail-on", "none"]).status.success());
    }
}

#[test]
fn an_unusable_baseline_is_an_input_error() {
    let scratch = Scratch::new("diag-bad-baseline");
    let bad = scratch.write("baseline.json", "not json");
    let bad = bad.to_str().unwrap();
    for args in [
        &["--baseline", bad, "--source", "set x 1"][..],
        &["--baseline", "/no/such/report", "--source", "set x 1"],
        &[
            "--baseline",
            bad,
            "--format",
            "sarif",
            "--source",
            "set x 1",
        ],
    ] {
        assert_eq!(diag(args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn the_failure_threshold_changes_the_exit_code_and_not_the_report() {
    let args = ["--json", "--source", "puts $missing"];
    let default = diag(&args);
    let errors_only = diag(&[&args[..], &["--fail-on", "error"]].concat());
    assert_eq!(default.status.code(), Some(1));
    assert_eq!(errors_only.status.code(), Some(0));
    assert_eq!(default.stdout, errors_only.stdout);
}

#[test]
fn source_suppressions_can_be_ignored_without_ignoring_flags() {
    let source =
        "# tcl-lsp: disable=W100\nset n 1\nset m [expr $n+1]\n# noqa: W210\nputs $missing\n";
    let codes = |extra: &[&str]| -> Vec<(String, u64)> {
        let output = diag(&[&["--json", "--source", source], extra].concat());
        json(&output)[0]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["code"].as_str().unwrap().to_owned(),
                    row["line"].as_u64().unwrap(),
                )
            })
            .filter(|(code, _)| code == "W100" || code == "W210")
            .collect()
    };
    assert_eq!(codes(&[]), []);
    let all = "--ignore-source-suppressions";
    assert_eq!(
        codes(&[all]),
        [("W100".to_owned(), 3), ("W210".to_owned(), 5)]
    );
    assert_eq!(codes(&[all, "--disable", "W210"]), [("W100".to_owned(), 3)]);
}

#[test]
fn directory_scans_use_the_given_extensions_in_input_order() {
    let scratch = Scratch::new("diag-extension");
    let explicit = scratch.write("explicit.tcl", "puts explicit\n");
    scratch.write("batch/z.custom", "puts z\n");
    let first = scratch.write("batch/a.CUSTOM", "puts a\n");
    scratch.write("batch/child/b.custom", "puts b\n");
    scratch.write("batch/skip.tcl", "puts ordinary\n");
    scratch.write("extra/c.custom", "puts c\n");
    let output = tcl()
        .args(["diag", "--json", "--extension", ".CUSTOM"])
        .arg(explicit)
        .arg(scratch.0.join("batch"))
        .arg(first)
        .arg(scratch.0.join("extra"))
        .reused_output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report = json(&output);
    let names: Vec<_> = report
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            std::path::Path::new(row["file"].as_str().unwrap())
                .file_name()
                .unwrap()
        })
        .collect();
    assert_eq!(
        names,
        [
            "explicit.tcl",
            "a.CUSTOM",
            "z.custom",
            "b.custom",
            "c.custom"
        ]
    );
    let invalid = diag(&["--extension", "../custom", scratch.0.to_str().unwrap()]);
    assert_eq!(invalid.status.code(), Some(2), "{invalid:?}");
}
