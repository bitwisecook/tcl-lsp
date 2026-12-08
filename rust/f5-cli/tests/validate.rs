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

//! Tests for `f5 validate` (alias `lint`).
//!
//! These are direct CLI-behaviour checks (no external golden/fixture
//! comparison): the `lint` alias must produce output identical to
//! `validate` for the same input, and a missing input file must fail with
//! the documented exit code and stderr message.
//!
//! The lint engine is a *sibling* of the query engine — it walks the BIG-IP
//! model directly (reusing `tcl-bigip`'s model, the `tcl-irules` object-ref
//! walker, and the `tcl-registry` event set) rather than the query DSL.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Run `f5-query`, asserting the exit code and returning stdout/stderr.
fn run(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_f5-query"))
        .args(args)
        .output()
        .expect("failed to spawn f5-query binary");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

// Alias: `lint` == `validate`.

#[test]
fn lint_alias_matches_validate() {
    let dir = fixtures_dir();
    let conf = dir.join("validate-rules.conf");
    let conf = conf.to_str().unwrap();
    let (vc, vout, _) = run(&["validate", conf, "--format", "json"]);
    let (lc, lout, _) = run(&["lint", conf, "--format", "json"]);
    assert_eq!(vout, lout, "lint alias output differs from validate");
    assert_eq!(vc, lc, "lint alias exit code differs from validate");
}

// JSON output pins the `"category"` field's wire spelling: the enum backing
// this must not change what's on the wire.

#[test]
fn json_category_field_is_config_or_irule() {
    let dir = fixtures_dir();
    let conf = dir.join("validate-rules.conf");
    let conf = conf.to_str().unwrap();
    let (code, stdout, _) = run(&["validate", conf, "--format", "json"]);
    assert_eq!(code, 1, "expected exit 1 for warning-severity findings");
    assert!(
        stdout.contains("\"category\": \"config\""),
        "expected a config-category finding in JSON output: {stdout}"
    );
    assert!(
        stdout.contains("\"category\": \"irule\""),
        "expected an irule-category finding in JSON output: {stdout}"
    );
    // Every category value in the output must be one of the two — no stray
    // spelling leaked from the enum's Debug/variant names.
    for line in stdout.lines().filter(|l| l.contains("\"category\":")) {
        assert!(
            line.contains("\"config\"") || line.contains("\"irule\""),
            "unexpected category spelling: {line}"
        );
    }
}

// Input error: missing file → `error: not a file: <path>` on stderr,
//    exit 2 (the OS-error path).

#[test]
fn missing_file_errors() {
    let (code, stdout, stderr) = run(&["validate", "/nonexistent/does-not-exist.conf"]);
    assert_eq!(code, 2, "expected exit 2 on missing input");
    assert_eq!(stdout, "", "no stdout expected on input error");
    assert_eq!(
        stderr, "error: not a file: /nonexistent/does-not-exist.conf\n",
        "stderr mismatch on input error"
    );
}

#[test]
fn source_findings_use_the_winning_rule_file_and_keep_their_precise_range() {
    let dir = std::env::temp_dir().join(format!("f5-validate-origin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let virtuals = dir.join("virtuals.conf");
    let rules = dir.join("active rules.conf");
    std::fs::write(
        &virtuals,
        "#TMSH-VERSION: 21.1.0.1\n\
         ltm rule /Common/timer { when HTTP_REQUEST { return } }\n\
         ltm virtual /Common/web {\n\
             ip-protocol tcp\n\
             profiles { /Common/http { } /Common/tcp { } }\n\
             rules { /Common/timer }\n\
         }\n",
    )
    .unwrap();
    let callback = r#"        after 50 {set mark "😀"; log local0. [HTTP::header value "X-Mark"]}"#;
    std::fs::write(
        &rules,
        format!("ltm rule /Common/timer {{\n    when HTTP_REQUEST {{\n{callback}\n    }}\n}}\n"),
    )
    .unwrap();
    let first = virtuals.to_str().unwrap();
    let second = rules.to_str().unwrap();
    let (code, json, stderr) = run(&["validate", first, second, "--format", "json"]);
    assert_eq!((code, stderr.as_str()), (0, ""));
    let report: serde_json::Value = serde_json::from_str(&json).unwrap();
    let matches: Vec<_> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["ruleId"] == "BIGIP6041")
        .collect();
    let [finding] = matches.as_slice() else {
        panic!("expected one timer finding: {json}");
    };
    let start = callback.find("HTTP::header").unwrap();
    let column = callback[..start].encode_utf16().count() + 1;
    let end_column = column + r#"HTTP::header value "X-Mark""#.len();
    assert!(
        finding["source"]
            .as_str()
            .unwrap()
            .ends_with("/active%20rules.conf")
    );
    assert_eq!(finding["category"], "irule");
    assert_eq!(finding["severity"], "info");
    assert_eq!(finding["fullPath"], "/Common/timer");
    assert_eq!(finding["line"], 3);
    assert_eq!(finding["column"], column);
    assert_eq!(finding["endLine"], 3);
    assert_eq!(finding["endColumn"], end_column);

    let (_, sarif, _) = run(&["validate", first, second, "--format", "sarif"]);
    let report: serde_json::Value = serde_json::from_str(&sarif).unwrap();
    let results = report["runs"][0]["results"].as_array().unwrap();
    let timer = results
        .iter()
        .find(|row| row["ruleId"] == "BIGIP6041")
        .unwrap();
    let location = &timer["locations"][0]["physicalLocation"];
    assert!(
        location["artifactLocation"]["uri"]
            .as_str()
            .unwrap()
            .ends_with("/active%20rules.conf")
    );
    assert_eq!(location["region"]["startColumn"], column);
    assert_eq!(location["region"]["endColumn"], end_column);

    for filters in [["--category", "config"], ["--severity", "warning"]] {
        let (_, stdout, _) = run(&["validate", first, second, filters[0], filters[1]]);
        assert!(!stdout.contains("BIGIP6041"), "{stdout}");
    }
    let (_, reverse, _) = run(&["validate", second, first]);
    assert!(!reverse.contains("BIGIP6041"), "{reverse}");

    let compiled = std::fs::read_to_string(&rules).unwrap();
    std::fs::write(&rules, format!("#TMSH-VERSION: 21.1.0.2\n{compiled}")).unwrap();
    let (_, conflict, _) = run(&["validate", first, second]);
    assert!(!conflict.contains("BIGIP6041"), "{conflict}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn virtual_profile_findings_use_the_winning_virtual_and_cross_file_rule() {
    let dir =
        std::env::temp_dir().join(format!("f5-validate-virtual-origin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let base = dir.join("base-virtual.conf");
    let rule = dir.join("split-rule.conf");
    let winner = dir.join("winning-virtual.conf");
    std::fs::write(
        &base,
        "ltm virtual /Common/web {\n    profiles { /Common/http { } /Common/tcp { } }\n    rules { /Common/split_rule }\n}\n",
    )
    .unwrap();
    std::fs::write(
        &rule,
        "ltm rule /Common/split_rule {\n    when HTTP_REQUEST { return }\n}\n",
    )
    .unwrap();
    let winner_source = "# winning definition\nltm virtual /Common/web {\n    profiles { /Common/tcp { } }\n    rules { /Common/split_rule }\n    description {😀 route} }";
    std::fs::write(&winner, winner_source).unwrap();

    let base = base.to_str().unwrap();
    let rule = rule.to_str().unwrap();
    let winner = winner.to_str().unwrap();
    let (code, json, stderr) = run(&[
        "validate",
        base,
        rule,
        winner,
        "--format",
        "json",
        "--category",
        "config",
    ]);
    assert_eq!((code, stderr.as_str()), (1, ""));
    let report: serde_json::Value = serde_json::from_str(&json).unwrap();
    let matches: Vec<_> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["ruleId"] == "BIGIP6038")
        .collect();
    let [finding] = matches.as_slice() else {
        panic!("expected one BIGIP6038 finding from the merged rule and winning virtual: {json}");
    };
    assert_eq!(finding["category"], "config");
    assert_eq!(finding["fullPath"], "/Common/web");
    assert!(
        finding["source"]
            .as_str()
            .unwrap()
            .ends_with("/winning-virtual.conf")
    );
    assert_eq!(finding["line"], 2);
    let body_start = winner_source.lines().nth(1).unwrap();
    let open_brace = body_start.find('{').unwrap();
    let start_column = body_start[..open_brace].encode_utf16().count() + 1;
    assert_eq!(finding["column"], start_column);
    assert_eq!(finding["endLine"], 5);
    let end_column = winner_source.lines().nth(4).unwrap().encode_utf16().count() + 1;
    assert_eq!(finding["endColumn"], end_column);

    // The earlier definition names the factory /Common/http profile without
    // declaring its stanza. Reversing the winner uses that canonical factory
    // identity and suppresses the event/profile diagnostic.
    let (code, reversed, stderr) = run(&[
        "validate",
        winner,
        rule,
        base,
        "--format",
        "json",
        "--category",
        "config",
    ]);
    assert_eq!((code, stderr.as_str()), (0, ""));
    assert!(!reversed.contains("BIGIP6038"), "{reversed}");

    std::fs::write(
        winner,
        winner_source.replace("/Common/tcp", "/Common/vendor_profile"),
    )
    .unwrap();
    let (code, unresolved, stderr) = run(&[
        "validate",
        base,
        rule,
        winner,
        "--format",
        "json",
        "--category",
        "config",
    ]);
    assert_eq!((code, stderr.as_str()), (0, ""));
    assert!(!unresolved.contains("BIGIP6038"), "{unresolved}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn source_findings_resolve_data_groups_from_other_inputs_without_a_release_header() {
    let dir = std::env::temp_dir().join(format!("f5-validate-datagroup-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let group = dir.join("group.conf");
    let rule = dir.join("rule.conf");
    std::fs::write(
        &group,
        "ltm data-group internal /Common/routes {\n\
             type string\n\
             records { /foo { data one } /bar { data two } }\n\
         }\n",
    )
    .unwrap();
    std::fs::write(
        &rule,
        "ltm rule /Common/router {\n\
             when HTTP_REQUEST {\n\
                 set names_index [lsearch -exact [class names /Common/routes] /foo]\n\
             }\n\
         }\n",
    )
    .unwrap();
    let (code, json, stderr) = run(&[
        "validate",
        rule.to_str().unwrap(),
        group.to_str().unwrap(),
        "--format",
        "json",
    ]);
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!((code, stderr.as_str()), (0, ""));
    let report: serde_json::Value = serde_json::from_str(&json).unwrap();
    let findings = report["findings"].as_array().unwrap();
    let [finding] = findings.as_slice() else {
        panic!("expected one enumeration finding: {json}");
    };
    assert_eq!(finding["ruleId"], "BIGIP6045");
    assert_eq!(finding["fullPath"], "/Common/router");
    assert_eq!(finding["line"], 3);
    assert!(finding["source"].as_str().unwrap().ends_with("/rule.conf"));
}

#[test]
fn repeated_stdin_retains_the_first_document_and_version_uses_only_file_headers() {
    let model = "ltm rule /Common/timer {\n\
                     when HTTP_REQUEST {\n\
                         #TMSH-VERSION: 21.1.0.1\n\
                         after 50 {log local0. [HTTP::uri]}\n\
                     }\n\
                 }\n\
                 ltm virtual /Common/web {\n\
                     ip-protocol tcp\n\
                     profiles { /Common/http { } /Common/tcp { } }\n\
                     rules { /Common/timer }\n\
                 }\n";
    for (header, expected) in [
        ("#TMSH-VERSION: 21.1.0.1\n", true),
        ("#TMSH-VERSION: 21.1.0.1\n#TMSH-VERSION: 21.1.0.2\n", false),
        ("", false),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_f5-query"))
            .args(["validate", "-", "-", "--format", "json"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = command.stdin.take().unwrap();
        write!(input, "{header}{model}").unwrap();
        drop(input);
        let output = command.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(stdout.contains("BIGIP6041"), expected, "{stdout}");
        if expected {
            assert!(stdout.contains("stdin://input"), "{stdout}");
        }
    }
}
