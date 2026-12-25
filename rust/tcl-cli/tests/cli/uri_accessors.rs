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
fn diag_refines_normalization_advice_at_proven_decoded_path_comparisons() {
    let source = r"when HTTP_REQUEST {
    set note {😀}; if {[URI::decode [HTTP::path]] eq {/api/health}} {return}
    if {{/api/health} equals [::URI::decode [::HTTP::path]]} {return}
    if {[URI::decode [HTTP::path]] starts_with {/api/}} {return}
    set saved [URI::decode [HTTP::path]]
    if {$saved eq {/api/health}} {return}
    if {[URI::decode [HTTP::query]] eq {/api/health}} {return}
    if {[URI::decode [HTTP::path -normalized]] eq {/api/health}} {return}
    if {[URI::decode [HTTP::path]] eq $route} {return}
    if {0 && [URI::decode [HTTP::path]] eq {/api/health}} {return}
    set changed [URI::decode [HTTP::path]]
    set changed /other
    if {$changed eq {/api/health}} {return}
    log local0. [URI::decode [HTTP::path]]
    log local0. [HTTP::path]
    if {[URI::decode [HTTP::path]] eq {/api/./health}} {return}
    if {[URI::decode [HTTP::path]] eq {/api//health}} {return}
}
when HTTP_RESPONSE {
    if {[URI::decode [HTTP::path]] eq {/api/health}} {return}
}";
    let findings = uri_findings(source, "IRULE3102");
    let observations: Vec<_> = findings
        .iter()
        .filter(|(_, _, _, message)| message.contains("decoding kept dot segments"))
        .collect();
    assert_eq!(
        observations
            .iter()
            .map(|(line, ..)| *line)
            .collect::<Vec<_>>(),
        [2, 3, 4, 5],
        "{findings:?}"
    );
    for (line, start, end, message) in observations {
        let text = source.lines().nth(*line - 1).unwrap();
        let head = if *line == 3 {
            "::HTTP::path"
        } else {
            "HTTP::path"
        };
        let offset = text.find(head).unwrap();
        assert_eq!(*start, text[..offset].encode_utf16().count() + 1);
        assert_eq!(*end, *start + head.len());
        assert!(
            message.contains("BIG-IP 21.1.0.1 build 0.0.26"),
            "{message}"
        );
        assert!(message.contains("HTTP::path -normalized"), "{message}");
    }
    assert!(!findings.iter().any(|(line, ..)| matches!(line, 8 | 15)));
}

#[test]
fn diag_keeps_generic_normalization_advice_for_unproven_decode_bindings() {
    let comparison =
        "when HTTP_REQUEST { if {[URI::decode [HTTP::path]] eq {/api/health}} {return} }";
    for setup in [
        "proc URI::decode {value} {return $value}",
        "proc ::other::URI::decode {value} {return $value}",
        "when RULE_INIT { set script {rename URI::decode ::replacement}; eval $script }",
    ] {
        let source = format!("{setup}\n{comparison}");
        let findings = uri_findings(&source, "IRULE3102");
        assert!(!findings.is_empty(), "{source}");
        assert!(
            findings
                .iter()
                .all(|(_, _, _, message)| !message.contains("decoding kept dot segments")),
            "{source}\n{findings:?}"
        );
    }

    let traced = r"when HTTP_REQUEST {
        set saved [URI::decode [HTTP::path]]
        trace variable saved r callback
        if {$saved eq {/api/health}} {return}
    }";
    let findings = uri_findings(traced, "IRULE3102");
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(!findings[0].3.contains("decoding kept dot segments"));
}

fn uri_findings(source: &str, code: &str) -> Vec<(usize, usize, usize, String)> {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .env(
            "XDG_CONFIG_HOME",
            std::env::temp_dir().join("tcl-uri-accessors-no-config"),
        )
        .output()
        .expect("run tcl diag");
    let sarif: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag SARIF");
    let mut findings: Vec<_> = sarif["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|result| result["ruleId"] == code)
        .flat_map(|result| {
            let message = result["message"]["text"].as_str().unwrap();
            result["locations"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |location| {
                    let region = &location["physicalLocation"]["region"];
                    let number =
                        |field: &str| usize::try_from(region[field].as_u64().unwrap()).unwrap();
                    (
                        number("startLine"),
                        number("startColumn"),
                        number("endColumn"),
                        message.to_owned(),
                    )
                })
        })
        .collect();
    findings.sort_unstable();
    findings
}

#[test]
fn diag_uses_parsed_http_components_and_keeps_saved_uri_semantics() {
    let source = r#"when HTTP_REQUEST {
    set direct [URI::query [HTTP::uri]]
    set normalized [URI::query [HTTP::uri -normalized]]
    set named [URI::query [HTTP::uri] mode]
    set dirs [URI::path [HTTP::uri]]
    set saved [HTTP::uri -normalized]
    HTTP::path /rewritten
    HTTP::query mode=changed
    HTTP::uri /new?mode=current
    set old [URI::query $saved]
    set old_path [regexp {^/api/} $saved]
    set prefix [regexp -expanded { ^ /api/ } [HTTP::uri]]
    regexp -nocase {^mode=} [HTTP::uri -normalized]
    set escaped [regexp "^/api/\\u0061" [HTTP::uri]]
    if {[regexp {^/api/} [HTTP::uri]]} { return }
    regexp {^/api/[?]mode=} [HTTP::uri]
    regexp {mode=} [HTTP::uri]
    regexp -start 1 {^/api/} [HTTP::uri]
    regexp -about {^/api/} [HTTP::uri]
    regexp -inline {^/api/} [HTTP::uri]
    regexp {^/api/} [HTTP::uri] matched
    regexp -lineanchor {^/api/} [HTTP::uri]
    set dynamic [HTTP::method]
    regexp $dynamic [HTTP::uri]
    set pattern {^/api/}
    regexp -- $pattern [HTTP::uri]
    regexp {^/api[/?]branch} [HTTP::uri]
}"#;
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--json",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let findings: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|item| item["code"] == "IRULE3103")
        .collect();
    let lines: Vec<_> = findings
        .iter()
        .map(|item| item["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [2, 3, 10, 11, 12, 13, 14, 15, 26], "{report}");
    for (finding, fragment) in findings.iter().zip([
        "URI::query",
        "URI::query",
        "URI::query",
        "$saved",
        "[HTTP::uri]",
        "[HTTP::uri -normalized]",
    ]) {
        let line = usize::try_from(finding["line"].as_u64().unwrap()).unwrap();
        let line = source.lines().nth(line - 1).unwrap();
        let expected = line.find(fragment).unwrap() + 1;
        assert_eq!(
            finding["column"].as_u64(),
            Some(expected as u64),
            "{finding}"
        );
    }
    for (index, accessor) in [
        (1, "HTTP::query -normalized"),
        (2, "HTTP::query -normalized"),
        (3, "HTTP::path -normalized"),
        (5, "HTTP::query -normalized"),
    ] {
        assert!(
            findings[index]["message"]
                .as_str()
                .unwrap()
                .contains(accessor),
            "{report}"
        );
    }
    for index in [2, 3] {
        assert!(
            findings[index]["message"]
                .as_str()
                .unwrap()
                .contains("alongside the original getter"),
            "{report}"
        );
    }
}

#[test]
fn diag_explains_why_path_cannot_supply_the_request_query() {
    let source = r"when HTTP_REQUEST {
    set full [URI::query [HTTP::path]]
    set named [URI::query [HTTP::path] mode]
    set correct [URI::query [HTTP::uri] mode]
    set setter [URI::query [HTTP::path /new] mode]
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--json",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let findings: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|item| item["code"] == "IRULE3103")
        .collect();
    assert_eq!(findings.len(), 2, "{report}");
    for ((line, accessor), finding) in [(2, "[HTTP::query]"), (3, "[HTTP::uri]")]
        .into_iter()
        .zip(findings)
    {
        let source_line = source.lines().nth(line - 1).unwrap();
        let column = source_line.find("[HTTP::path]").unwrap() + 1;
        assert_eq!(finding["line"].as_u64(), Some(line as u64), "{finding}");
        assert_eq!(finding["column"].as_u64(), Some(column as u64), "{finding}");
        assert!(
            finding["message"].as_str().unwrap().contains(accessor),
            "{finding}"
        );
    }
}

#[test]
fn normalized_path_is_not_the_request_query_and_reports_the_subject_range() {
    let source = r"when HTTP_REQUEST {
    set note {😀}; set whole [URI::query [HTTP::path -normalized]]
    set note {😀}; set named [URI::query [HTTP::path -normalized] mode]
    set note {😀}; set raw [URI::query [HTTP::path] mode]
    set literal [URI::query {[HTTP::path -normalized]}]
    set setter [URI::query [HTTP::path /new] mode]
    set dynamic [URI::query [HTTP::path $option] mode]
    set nested [URI::query [HTTP::path [set option -normalized]] mode]
    set multi [URI::query [HTTP::path -normalized extra] mode]
    set escaped [URI::query [HTTP::path \x2dnormalized] mode]
    set multi_command [URI::query [HTTP::path -normalized; HTTP::method] mode]
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("SARIF JSON");
    let findings: Vec<_> = report["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["ruleId"] == "IRULE3103")
        .collect();
    assert_eq!(findings.len(), 3, "{report}");
    for (finding, line_number, subject, target) in [
        (
            findings[0],
            2,
            "[HTTP::path -normalized]",
            "[HTTP::query -normalized]",
        ),
        (
            findings[1],
            3,
            "[HTTP::path -normalized]",
            "[HTTP::uri -normalized]",
        ),
        (findings[2], 4, "[HTTP::path]", "[HTTP::uri]"),
    ] {
        let line = source.lines().nth(line_number - 1).unwrap();
        let offset = line.find(subject).unwrap();
        let start = u64::try_from(line[..offset].encode_utf16().count() + 1).unwrap();
        let end = start + u64::try_from(subject.encode_utf16().count()).unwrap();
        let region = &finding["locations"][0]["physicalLocation"]["region"];
        assert_eq!(region["startLine"], line_number);
        assert_eq!(region["endLine"], line_number);
        assert_eq!(region["startColumn"], start);
        assert_eq!(region["endColumn"], end);
        assert!(
            finding["message"]["text"]
                .as_str()
                .unwrap()
                .contains(target)
        );
    }
}

#[test]
fn normalized_path_query_advice_requires_original_command_bindings() {
    for setup in [
        "proc HTTP::path {args} { return /custom?mode=x }",
        "proc URI::query {args} { return custom }",
        "proc HTTP::uri {args} { return /custom?mode=x }",
        "proc HTTP::query {args} { return mode=x }",
        "proc ::example::HTTP::path {args} { return /custom?mode=x }",
        "proc ::example::URI::query {args} { return custom }",
    ] {
        let source = format!(
            "{setup}\nwhen HTTP_REQUEST {{\n set a [URI::query [HTTP::path -normalized]]\n set b [URI::query [HTTP::path -normalized] mode]\n set c [URI::query [HTTP::path] mode]\n set nested [string tolower [URI::query [HTTP::path] mode]]\n}}"
        );
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args([
                "diag",
                "--json",
                "--dialect",
                "f5-irules",
                "--source",
                &source,
            ])
            .output()
            .expect("run tcl diag");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
        assert!(
            report[0]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["code"] != "IRULE3103"),
            "{source}\n{report}"
        );
    }
}

#[test]
fn saved_path_query_advice_preserves_snapshot_time_and_subject_range() {
    let source = r"when HTTP_REQUEST {
    set saved [HTTP::path]
    HTTP::uri /new?mode=other
    set note {😀}; set whole [URI::query $saved]
    set note {😀}; set named [URI::query ${saved} mode]
    set normalized [HTTP::path -normalized]
    HTTP::query mode=changed
    set note {😀}; set normalized_named [URI::query $normalized mode]
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let findings: Vec<_> = report["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["ruleId"] == "IRULE3103")
        .collect();
    assert_eq!(findings.len(), 3, "{report}");
    for (finding, line_number, subject, accessor) in [
        (findings[0], 4, "$saved", "HTTP::query"),
        (findings[1], 5, "${saved}", "HTTP::uri"),
        (findings[2], 8, "$normalized", "HTTP::uri -normalized"),
    ] {
        let line = source.lines().nth(line_number - 1).unwrap();
        let offset = line.find(subject).unwrap();
        let start = u64::try_from(line[..offset].encode_utf16().count() + 1).unwrap();
        let region = &finding["locations"][0]["physicalLocation"]["region"];
        assert_eq!(region["startLine"], line_number);
        assert_eq!(region["startColumn"], start);
        assert_eq!(
            region["endColumn"],
            start + u64::try_from(subject.len()).unwrap()
        );
        let message = finding["message"]["text"].as_str().unwrap();
        assert!(
            message.contains(accessor) && message.contains("alongside the original"),
            "{message}"
        );
    }
}

#[test]
fn saved_path_query_abstains_on_unstable_or_unproven_values() {
    for middle in [
        "set saved $other",
        "set name saved; set $name /replacement",
        "unknown_command",
        "upvar 1 other saved",
        "trace variable saved r callback",
        "set saved [string trim $saved]",
        "if {$flag} {set saved $other}",
        "set output q; set $output [URI::query $saved]",
    ] {
        let source = format!(
            "when HTTP_REQUEST {{\n set saved [HTTP::path]\n {middle}\n set q [URI::query $saved]\n}}"
        );
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args([
                "diag",
                "--json",
                "--dialect",
                "f5-irules",
                "--source",
                &source,
            ])
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(
            report[0]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["code"] != "IRULE3103"),
            "{source}\n{report}"
        );
    }
}

#[test]
fn saved_path_copies_and_agreeing_joins_retain_snapshot_ranges() {
    let source = r"when HTTP_REQUEST {
    set origin [HTTP::path -normalized]
    set copy ${origin}
    HTTP::uri /changed?x=1
    set note {😀}; set one [URI::query ${copy} mode]
    if {$flag} {set joined [HTTP::path]} else {set joined [HTTP::path]}
    HTTP::query x=changed
    set note {😀}; set two [URI::query $joined]
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let findings: Vec<_> = report["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["ruleId"] == "IRULE3103")
        .collect();
    assert_eq!(findings.len(), 2, "{report}");
    for (finding, line_number, subject, accessor) in [
        (findings[0], 5, "${copy}", "HTTP::uri -normalized"),
        (findings[1], 8, "$joined", "HTTP::query"),
    ] {
        let line = source.lines().nth(line_number - 1).unwrap();
        let offset = line.find(subject).unwrap();
        let start = u64::try_from(line[..offset].encode_utf16().count() + 1).unwrap();
        let region = &finding["locations"][0]["physicalLocation"]["region"];
        assert_eq!(region["startLine"], line_number);
        assert_eq!(region["startColumn"], start);
        assert_eq!(
            region["endColumn"],
            start + u64::try_from(subject.len()).unwrap()
        );
        let message = finding["message"]["text"].as_str().unwrap();
        assert!(
            message.contains(accessor) && message.contains("whenever you save the path"),
            "{message}"
        );
    }
}

#[test]
fn saved_path_copies_and_joins_abstain_for_mixed_or_observable_inputs() {
    for body in [
        "set origin [HTTP::path]; set origin $other; set copy $origin",
        "set origin [HTTP::path]; trace variable origin r callback; set copy $origin",
        "set origin [HTTP::path]; set copy $origin; set name copy; set $name changed",
        "set origin [HTTP::path]; set copy $origin; unknown_command",
        "if {$flag} {set copy [HTTP::path]} else {set copy [HTTP::uri]}",
        "if {$flag} {set copy [HTTP::path]} else {set copy [HTTP::path -normalized]}",
        "if {$flag} {set copy [HTTP::path]}",
        "set origin [HTTP::path]; set copy [string trim $origin]",
    ] {
        let source = format!("when HTTP_REQUEST {{\n {body}\n set q [URI::query $copy]\n}}");
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args([
                "diag",
                "--json",
                "--dialect",
                "f5-irules",
                "--source",
                &source,
            ])
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(
            report[0]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["code"] != "IRULE3103"),
            "{source}\n{report}"
        );
    }
}

#[test]
fn irule3103_condition_advice_marks_the_operand_and_skips_dead_queries() {
    let source = r"when HTTP_REQUEST {
    set note {😀}; if {[HTTP::uri] starts_with {/docs}} {return}
    if {[URI::query [HTTP::path -normalized] mode] eq {}} {return}
    if {[regexp {^/api/} [HTTP::uri]]} {return}
    set uri [HTTP::uri]
    if {[string match -nocase {/docs/*} $uri]} {return}
    if {0 && [URI::query [HTTP::path -normalized] mode] eq {}} {return}
    if {1 ? 0 : [URI::query [HTTP::path -normalized] mode] eq {}} {return}
    if {(0 && [HTTP::uri]) && [URI::query [HTTP::path -normalized] mode] eq {}} {return}
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--fail-on",
            "none",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let findings: Vec<_> = report["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["ruleId"] == "IRULE3103")
        .collect();
    assert_eq!(findings.len(), 4, "{report}");
    for (index, (line_number, subject)) in [
        (2, "[HTTP::uri]"),
        (3, "[HTTP::path -normalized]"),
        (4, "[HTTP::uri]"),
        (6, "$uri"),
    ]
    .into_iter()
    .enumerate()
    {
        let line = source.lines().nth(line_number - 1).unwrap();
        let offset = line.find(subject).unwrap();
        let column = line[..offset].encode_utf16().count() + 1;
        let region = &findings[index]["locations"][0]["physicalLocation"]["region"];
        assert_eq!(region["startLine"], line_number, "{report}");
        assert_eq!(region["startColumn"], column, "{report}");
        assert_eq!(region["endColumn"], column + subject.len(), "{report}");
    }
}

#[test]
fn irule3103_expression_assignments_mark_the_uri_operand() {
    let source = r"when HTTP_REQUEST {
    set saved [HTTP::path -normalized]
    HTTP::uri /changed?mode=new
    set note {😀}; set by_path [expr {[HTTP::uri] starts_with {/docs}}]
    set nested [expr {[URI::query [HTTP::path -normalized] mode] eq {}}]
    set rx [expr {[regexp {^/api/} [HTTP::uri]]}]
    set saved [::expr {[URI::query ${saved} mode] ne {} && [URI::query $saved] eq {}}]
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--fail-on",
            "none",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let findings: Vec<_> = report["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["ruleId"] == "IRULE3103")
        .collect();
    assert_eq!(findings.len(), 5, "{report}");
    for (finding, line_number, subject, accessor) in [
        (findings[0], 4, "[HTTP::uri]", "HTTP::path"),
        (
            findings[1],
            5,
            "[HTTP::path -normalized]",
            "[HTTP::uri -normalized]",
        ),
        (findings[2], 6, "[HTTP::uri]", "HTTP::path"),
        (findings[3], 7, "${saved}", "[HTTP::uri -normalized]"),
        (findings[4], 7, "$saved", "[HTTP::query -normalized]"),
    ] {
        let line = source.lines().nth(line_number - 1).unwrap();
        let offset = line.find(subject).unwrap();
        let column = line[..offset].encode_utf16().count() + 1;
        let region = &finding["locations"][0]["physicalLocation"]["region"];
        assert_eq!(region["startLine"], line_number, "{report}");
        assert_eq!(region["startColumn"], column, "{report}");
        assert_eq!(region["endColumn"], column + subject.len(), "{report}");
        assert!(
            finding["message"]["text"]
                .as_str()
                .unwrap()
                .contains(accessor),
            "{report}"
        );
    }
}

#[test]
fn saved_path_queries_in_expression_assignments_use_the_incoming_local_state() {
    let source = r"proc unbound {} {
    set saved [HTTP::path -normalized]
    ::set missing [::expr {$missing && [URI::query $saved mode] eq {}}]
}
proc both_arms {flag} {
    set saved [HTTP::path]
    set result [expr {($flag ? $missing : $absent) && [URI::query $saved mode] eq {}}]
}
proc reachable {flag} {
    set saved [HTTP::path -normalized]
    set note {😀}; ::set saved [::expr {($flag && $missing) || [URI::query ${saved} mode] eq {}}]
}
proc ordered {} {
    set saved [HTTP::path -normalized]
    set result [expr {[URI::query ${saved} before] ne {} && $missing && [URI::query $saved after] eq {}}]
}
proc maybe_bound {flag} {
    set saved [HTTP::path]
    if {$flag} {set missing 1}
    set result [expr {$missing && [URI::query $saved mode] eq {}}]
}
proc write_after_error {} {
    set saved [HTTP::path -normalized]
    set result [expr {[URI::query ${saved} before] ne {} && $missing && [set saved /unused]}]
}
proc bind_after_error {} {
    set saved [HTTP::path -normalized]
    set result [expr {[URI::query ${saved} before] ne {} && $missing && [set missing 1]}]
}
when CLIENT_ACCEPTED {set previous 1}
when HTTP_REQUEST {
    set saved [HTTP::path]
    set result [expr {$previous && [URI::query $saved mode] eq {}}]
}";
    let findings = uri_findings(source, "IRULE3103");
    let expected: Vec<_> = [
        (11, "${saved}"),
        (15, "${saved}"),
        (20, "$saved"),
        (24, "${saved}"),
        (28, "${saved}"),
        (33, "$saved"),
    ]
    .into_iter()
    .map(|(line, subject)| {
        let text = source.lines().nth(line - 1).unwrap();
        let offset = text.find(subject).unwrap();
        let start = text[..offset].encode_utf16().count() + 1;
        (line, start, start + subject.len())
    })
    .collect();
    let ranges: Vec<_> = findings
        .iter()
        .map(|&(line, start, end, _)| (line, start, end))
        .collect();
    assert_eq!(ranges, expected, "{findings:?}");
}

#[test]
fn saved_path_expression_assignments_preserve_effect_and_binding_guards() {
    for (setup, assignment) in [
        (
            "",
            "set result [expr {[URI::query $saved mode] ne {} && [set saved /new] ne {}}]",
        ),
        (
            "",
            "set result [expr {[set saved /new] ne {} && [URI::query $saved mode] ne {}}]",
        ),
        (
            "",
            "set result([set saved /new]) [expr {[URI::query $saved mode] ne {}}]",
        ),
        (
            "",
            "set result [expr {(0 && [set saved /new]) && [URI::query $saved mode] ne {}}]",
        ),
        (
            "proc expr {args} {return 0}\n",
            "set result [expr {[URI::query $saved mode] ne {}}]",
        ),
        (
            "",
            "trace variable saved r callback; set result [expr {[URI::query $saved mode] ne {}}]",
        ),
    ] {
        let source =
            format!("{setup}when HTTP_REQUEST {{\n set saved [HTTP::path]\n {assignment}\n}}");
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args([
                "diag",
                "--json",
                "--fail-on",
                "none",
                "--dialect",
                "f5-irules",
                "--source",
                &source,
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(
            report[0]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .all(|row| row["code"] != "IRULE3103"),
            "{source}\n{report}"
        );
    }
}

#[test]
fn saved_path_queries_in_read_only_conditions_mark_each_operand() {
    let source = r"when HTTP_REQUEST {
    set saved [HTTP::path -normalized]
    set copy $saved
    HTTP::uri /changed?mode=new
    set note {😀}; if {$flag && [URI::query ${copy} mode] eq {} && [URI::query $saved] eq {}} {return}
    if {$flag} {return} elseif {[URI::query $copy] eq {}} {return}
    while {[URI::query $saved mode] ne {}} {break}
    for {} {[URI::query $copy] ne {}} {} {break}
    set literal {/?mode=other}
    if {[URI::query $literal mode] ne {} && [URI::query $saved] ne {}} {return}
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let findings: Vec<_> = report["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["ruleId"] == "IRULE3103")
        .collect();
    assert_eq!(findings.len(), 6, "{report}");
    for (line_number, subject, accessor) in [
        (5, "${copy}", "HTTP::uri -normalized"),
        (5, "$saved", "HTTP::query -normalized"),
        (6, "$copy", "HTTP::query -normalized"),
        (7, "$saved", "HTTP::uri -normalized"),
        (8, "$copy", "HTTP::query -normalized"),
        (10, "$saved", "HTTP::query -normalized"),
    ] {
        let line = source.lines().nth(line_number - 1).unwrap();
        let offset = line.find(subject).unwrap();
        let start = u64::try_from(line[..offset].encode_utf16().count() + 1).unwrap();
        let finding = findings.iter().find(|finding| {
            let region = &finding["locations"][0]["physicalLocation"]["region"];
            region["startLine"] == line_number && region["startColumn"] == start
        });
        let finding = finding.unwrap_or_else(|| panic!("{line_number}:{start} {report}"));
        let region = &finding["locations"][0]["physicalLocation"]["region"];
        assert_eq!(
            region["endColumn"],
            start + u64::try_from(subject.len()).unwrap()
        );
        let message = finding["message"]["text"].as_str().unwrap();
        assert!(
            message.contains(accessor) && message.contains("whenever you save"),
            "{message}"
        );
    }
}

#[test]
fn saved_path_queries_in_conditions_abstain_on_effects_and_dead_operands() {
    for condition in [
        "if {0 && [URI::query $saved] ne {}} {return}",
        "if {1 || [URI::query $saved] ne {}} {return}",
        "if {0 ? [URI::query $saved] : 1} {return}",
        "if {(0 && [HTTP::uri]) && [URI::query $saved] ne {}} {return}",
        "if {[set saved [HTTP::uri]] ne {} && [URI::query $saved] ne {}} {return}",
        "if {[URI::query $saved] ne {} && [set saved [HTTP::uri]] ne {}} {return}",
        "if {[URI::query $saved [set saved mode]] ne {}} {return}",
        "if {\"[set saved changed]\" ne {} && [URI::query $saved] ne {}} {return}",
        "if {side_effect(1) && [URI::query $saved] ne {}} {return}",
        "if {$array([set saved changed]) && [URI::query $saved] ne {}} {return}",
        "trace variable flag r callback; if {$flag && [URI::query $saved] ne {}} {return}",
        "if \"[URI::query $saved] ne {}\" {return}",
        "while {[URI::query $saved] ne {}} {set saved [HTTP::uri]}",
    ] {
        let source = format!("when HTTP_REQUEST {{\n set saved [HTTP::path]\n {condition}\n}}");
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args([
                "diag",
                "--json",
                "--dialect",
                "f5-irules",
                "--source",
                &source,
            ])
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(
            report[0]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["code"] != "IRULE3103"),
            "{source}\n{report}"
        );
    }
}

#[test]
fn diag_requires_switch_arms_to_agree_on_the_uri_component() {
    let source = r"when HTTP_REQUEST {
    switch -regexp -- [HTTP::uri -normalized] {{^/doc/} { set route docs } {^/files/} { set route files } default { set route other }}
    set saved [HTTP::uri]
    HTTP::uri /new?mode=current
    switch -glob -- $saved {/doc/* { set route docs } /files/* { set route files } default { set route other }}
    switch -regexp -- [HTTP::uri] {{^/doc/} { set route docs } {^mode=} { set route query } default { set route other }}
    switch -regexp -- [HTTP::uri] {{^/doc/} { set route docs } {^/doc[/?]branch} { set route branch }}
    set dynamic [HTTP::method]
    switch -regexp -- [HTTP::uri] {^/doc/} { set route docs } $dynamic { set route method }
    switch -glob -- {[HTTP::uri]} {/foo/* { set route other }}
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--json",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let findings: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|item| item["code"] == "IRULE3103")
        .collect();
    let [direct, saved] = findings.as_slice() else {
        panic!("expected two component suggestions: {report}");
    };
    assert_eq!(direct["line"], 2);
    assert_eq!(direct["column"], 23);
    assert_eq!(saved["line"], 5);
    assert_eq!(saved["column"], 21);
    assert!(
        direct["message"]
            .as_str()
            .unwrap()
            .contains("HTTP::path -normalized")
    );
    assert!(
        saved["message"]
            .as_str()
            .unwrap()
            .contains("alongside the original getter")
    );
}

#[test]
fn saved_path_queries_respect_proven_unbound_proc_locals() {
    let source = r"proc before {} {
    set saved [HTTP::path]
    if {$missing && [URI::query $saved mode] eq {}} {return}
}
proc both_arms {flag} {
    set saved [HTTP::path]
    if {($flag ? $missing : $absent) && [URI::query $saved mode] eq {}} {return}
}
proc reachable {flag} {
    set saved [HTTP::path]
    set note {😀}; if {($flag && $missing) || [URI::query ${saved} mode] eq {}} {return}
}
proc ordered {} {
    set saved [HTTP::path]
    if {[URI::query ${saved} before] ne {} && $missing && [URI::query $saved after] eq {}} {return}
}
proc maybe_bound {flag} {
    set saved [HTTP::path]
    if {$flag} {set missing 1}
    if {$missing && [URI::query $saved mode] eq {}} {return}
}
proc write_after_error {} {
    set saved [HTTP::path]
    if {[URI::query ${saved} before] ne {} && $missing && [set saved /unused]} {return}
}
when CLIENT_ACCEPTED { set previous 1 }
when HTTP_REQUEST {
    set saved [HTTP::path]
    if {$previous && [URI::query $saved mode] eq {}} {return}
}";
    let findings = uri_findings(source, "IRULE3103");
    let expected: Vec<_> = [
        (11, "${saved}"),
        (15, "${saved}"),
        (20, "$saved"),
        (24, "${saved}"),
        (29, "$saved"),
    ]
    .into_iter()
    .map(|(line, subject)| {
        let text = source.lines().nth(line - 1).unwrap();
        let byte = text.find(subject).unwrap();
        let start = text[..byte].encode_utf16().count() + 1;
        (line, start, start + subject.len())
    })
    .collect();
    let ranges: Vec<_> = findings
        .iter()
        .map(|&(line, start, end, _)| (line, start, end))
        .collect();
    assert_eq!(ranges, expected, "{findings:?}");
}

#[test]
fn inline_path_queries_in_expressions_follow_proven_unbound_reads() {
    let source = r"proc dead {} {
    if {$missing && [URI::query [HTTP::path] mode] eq {}} {return}
}
proc both_arms {flag} {
    if {($flag ? $missing : $absent) && [URI::query [HTTP::path] mode] eq {}} {return}
}
proc alternate {flag} {
    set note {😀}; if {($flag && $missing) || [URI::query [HTTP::path -normalized] mode] eq {}} {return}
}
proc query_before_error {} {
    set note {😀}; set result [expr {[string equal [URI::query [HTTP::path -normalized] before] {}] && $missing && [URI::query [HTTP::path] after] eq {}}]
}
proc write_before_query {} {
    if {[set missing 1] && $missing && [URI::query [HTTP::path] mode] eq {}} {return}
}
proc non_query_warning {} {
    if {$missing && [HTTP::uri] starts_with {/sample} && [URI::query [HTTP::path] mode] eq {}} {return}
}
proc unknown_alternate {flag} {
    if {$flag ? ([clock seconds] && [URI::query [HTTP::path] mode] eq {}) : ($missing && [URI::query [HTTP::path -normalized] after] eq {})} {return}
}
when HTTP_REQUEST {
    if {$missing && [URI::query [HTTP::path] mode] eq {}} {return}
}";
    let findings = uri_findings(source, "IRULE3103");
    let expected: Vec<_> = [
        (8, "[HTTP::path -normalized]"),
        (11, "[HTTP::path -normalized]"),
        (14, "[HTTP::path]"),
        // The rest of lines 17 and 20 follows a read that raises.
        (20, "[HTTP::path]"),
        (23, "[HTTP::path]"),
    ]
    .into_iter()
    .map(|(line, subject)| {
        let text = source.lines().nth(line - 1).unwrap();
        let offset = text.find(subject).unwrap();
        let start = text[..offset].encode_utf16().count() + 1;
        (line, start, start + subject.len())
    })
    .collect();
    let ranges: Vec<_> = findings
        .iter()
        .map(|&(line, start, end, _)| (line, start, end))
        .collect();
    assert_eq!(ranges, expected, "{findings:?}");
}

#[test]
fn uri_glob_advice_requires_literal_component_delimiters() {
    let source = r#"when HTTP_REQUEST {
    set note {😀}; if {[HTTP::uri] matches_glob {/api/*}} {return}
    if {[HTTP::uri] matches_glob {[/&]*}} {return}
    if {[HTTP::uri] matches {/sample\?mode=*}} {return}
    if {[HTTP::uri] matches_glob "\\?mode=*"]} {return}
    set uri [HTTP::uri]
    if {[string match {[/&]*} $uri]} {return}
    string match "\\?mode=*" $uri
    if {[string match {*/static/*} $uri]} {return}
    switch -glob $uri {{/sample\?mode=*} {return} default {}}
    if {[HTTP::uri] matches_glob {*mode=*}} {return}
    set note {😀}; if {[HTTP::uri] matches_glob {/files/[0-9]*}} {return}
    if {[string match {/files/[9-0]*} $uri]} {return}
    switch -glob $uri {{/files/[a-z]*} {return} default {}}
    if {[HTTP::uri] matches_glob {/files/[9-A]*}} {return}
    if {[HTTP::uri] matches_glob {/files/[&=]*}} {return}
    if {[HTTP::uri] matches_glob {*mode=[-/]*}} {return}
    if {[HTTP::uri] matches_glob {/files/[a-]*}} {return}
}"#;
    let findings = uri_findings(source, "IRULE3103");
    assert_eq!(findings.len(), 6, "{findings:?}");
    for ((line, start, end, message), (expected_line, subject, accessor)) in findings.iter().zip([
        (2, "[HTTP::uri]", "HTTP::path"),
        (9, "$uri", "HTTP::path"),
        (11, "[HTTP::uri]", "HTTP::query"),
        (12, "[HTTP::uri]", "HTTP::path"),
        (13, "$uri", "HTTP::path"),
        (14, "$uri", "HTTP::path"),
    ]) {
        let text = source.lines().nth(expected_line - 1).unwrap();
        let offset = text.find(subject).unwrap();
        let expected_start = text[..offset].encode_utf16().count() + 1;
        assert_eq!(
            (*line, *start, *end),
            (
                expected_line,
                expected_start,
                expected_start + subject.len()
            )
        );
        assert!(message.contains(accessor), "{message}");
    }
}

#[test]
fn irule3103_skips_operands_after_a_proven_expression_error() {
    let source = r"when HTTP_REQUEST {
    set saved [HTTP::path]
    switch [HTTP::method] {
        DIV { if {1 / 0 && [URI::query [HTTP::path] mode] eq {}} { return } }
        TERNARY { if {1 / 0 ? [URI::query [HTTP::path] mode] eq {} : 0} { return } }
        MOD { set result [expr {(1 % -0) + [URI::query ${saved} mode]}] }
        BOTH { if {($choose ? 1 / 0 : 1 % 0) + [URI::query [HTTP::path] mode]} { return } }
        FOLLOWS { if {[URI::query ${saved} mode] eq {} && 1 / 0} { return } }
        ONE { if {($choose ? 1 / 0 : 1) + [URI::query [HTTP::path] mode]} { return } }
        FLOAT { if {1 / 0.0 && [URI::query [HTTP::path] mode] eq {}} { return } }
        VARIABLE { if {1 / $divisor && [URI::query [HTTP::path] mode] eq {}} { return } }
        SUCCEEDS { set result [expr {1 / 1 && [URI::query ${saved} mode] eq {}}] }
        FALSE_ONLY { if {($choose && 1 / 0) && [URI::query [HTTP::path] mode] eq {}} { return } }
        TRUE_ONLY { set result [expr {($choose || 1 / 0) || [URI::query ${saved} mode] eq {}}] }
        NEGATED { if {!($choose || 1 / 0) && [URI::query ${saved} mode] eq {}} { return } }
        ONE_ARM { if {($choose ? 0 : 1 / 0) && [URI::query [HTTP::path] mode] eq {}} { return } }
        ARITHMETIC { if {(($choose || 1 / 0) - 1) || [URI::query [HTTP::path] mode] eq {}} { return } }
        LIVE { if {($choose || 1 / 0) && [URI::query [HTTP::path] mode] eq {}} { return } }
        FIRST { if {([URI::query ${saved} before] ne {} && 1 / 0) && [URI::query $saved after] eq {}} { return } }
        WORD_NOT { if {(not ($choose or 1 / 0)) and ([URI::query [HTTP::path] mode] eq {})} { return } }
    }
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--json",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let findings: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|item| item["code"] == "IRULE3103")
        .collect();
    let lines: Vec<_> = findings
        .iter()
        .map(|item| item["line"].as_u64().expect("line number"))
        .collect();
    assert_eq!(lines, [8, 9, 10, 11, 12, 17, 18, 19], "{report}");
    let first_column = source.lines().nth(18).unwrap().find("${saved}").unwrap() + 1;
    assert_eq!(findings[7]["column"], first_column);
}

#[test]
fn irule3103_skips_operands_after_a_literal_float_remainder_error() {
    let source = r"when HTTP_REQUEST {
    set saved [HTTP::path]
    switch [HTTP::method] {
        LEFT { if {1 % 1.5 && [URI::query [HTTP::path] mode] eq {}} { return } }
        RIGHT { if {1.5 % 1 && [URI::query ${saved} mode] eq {}} { return } }
        ZERO { set result [expr {(1 % 0.0) + [URI::query ${saved} mode]}] }
        INTEGER { if {5 % 2 && [URI::query [HTTP::path] mode] eq {}} { return } }
        DIVISION { if {1 / 1.5 && [URI::query [HTTP::path] mode] eq {}} { return } }
        BEFORE { if {[URI::query ${saved} mode] ne {} && 1 % 1.5} { return } }
        ALTERNATE { if {($choose ? 1 % -1.5 : 1) && [URI::query $saved mode] eq {}} { return } }
        SKIP { if {0 && 1 % 1.5 && [URI::query [HTTP::path] mode] eq {}} { return } }
        REACHED { if {(0 || 1 % 1.5) && [URI::query $saved mode] eq {}} { return } }
        BYPASS { set note {😀}; if {(1 || 1.5 % 1) && [URI::query ${saved} mode] eq {}} { return } }
        DYNAMIC { if {$dividend % 1.5 && [URI::query $saved mode] eq {}} { return } }
    }
}";
    let findings = uri_findings(source, "IRULE3103");
    let expected = [
        (7, "[HTTP::path]"),
        (8, "[HTTP::path]"),
        (9, "${saved}"),
        (10, "$saved"),
        (13, "${saved}"),
        (14, "$saved"),
    ];
    assert_eq!(findings.len(), expected.len(), "{findings:?}");
    for ((line, start, end, _), (line_number, operand)) in findings.iter().zip(expected) {
        let text = source.lines().nth(line_number - 1).unwrap();
        let offset = text.find(operand).unwrap();
        let column = text[..offset].encode_utf16().count() + 1;
        assert_eq!(
            (*line, *start, *end),
            (line_number, column, column + operand.len()),
            "{findings:?}"
        );
    }
}

#[test]
fn diag_preserves_direct_raw_logging_and_warns_on_other_uses() {
    let source = r#"when HTTP_REQUEST {
    log local0. [HTTP::uri]
    if {[HTTP::uri] eq "/health"} { return }
    log local0. [URI::decode [HTTP::uri]]
    log local0. [HTTP::uri -normalized]
    log local0. [HTTP::uri; HTTP::method]
    set saved [HTTP::uri]
    log local0. $saved
    log [HTTP::uri] {message}
}"#;
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--json",
            "--enable",
            "IRULE3003",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let diagnostics = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array");
    let findings: Vec<_> = diagnostics
        .iter()
        .filter(|item| item["code"] == "IRULE3102")
        .map(|item| item["line"].as_u64().expect("line number"))
        .collect();
    assert_eq!(findings, [3, 4, 6, 7, 9], "{report}");
    assert!(
        diagnostics
            .iter()
            .any(|item| item["code"] == "IRULE3003" && item["line"] == 8),
        "{report}"
    );
}

#[test]
fn diag_proves_raw_logging_in_a_fresh_procedure_frame() {
    let source = r#"proc logged {} {
    set saved [HTTP::uri]
    log local0. $saved
    log local1. "${saved}"
    return
}
proc policy {} {
    set saved [HTTP::path]
    log local0. $saved
    if {$saved eq "/health"} { return }
    return
}
proc overwritten {} {
    set saved [HTTP::query]
    set saved "replacement"
    log local0. $saved
    return
}
proc returned {} {
    set saved [HTTP::uri]
    log local0. $saved
    return $saved
}
proc linked {} {
    global saved
    set saved [HTTP::uri]
    log local0. $saved
    return
}
proc decoded {} {
    set saved [HTTP::uri]
    log local0. [URI::decode $saved]
    return
}
proc remote {} {
    set saved [HTTP::uri]
    log 192.0.2.1 local0. $saved
    return
}
proc compound {} {
    set saved [HTTP::uri]
    log local0. "uri=$saved"
    return
}
when HTTP_REQUEST {
    call logged
}"#;
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--json",
            "--enable",
            "IRULE3003",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let diagnostics = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array");
    let findings: Vec<_> = diagnostics
        .iter()
        .filter(|item| item["code"] == "IRULE3102")
        .map(|item| item["line"].as_u64().expect("line number"))
        .collect();
    assert_eq!(findings, [8, 14, 20, 26, 31, 36, 41], "{report}");
    assert!(
        diagnostics
            .iter()
            .any(|item| item["code"] == "IRULE3003" && item["line"] == 3),
        "{report}"
    );
}

#[test]
fn diag_preserves_raw_logging_through_proven_scalar_copies() {
    let source = r#"proc logs {} {
    set saved [HTTP::uri]
    set copy ${saved}
    set backup "$copy"
    log local0. ${backup}
    log local0. $saved
    return
}
proc policy {} {
    set saved [HTTP::path]
    set copy $saved
    if {$copy eq "/health"} { return }
    log local0. $copy
    return
}
proc compound {} {
    set saved [HTTP::query]
    set copy "query=$saved"
    log local0. $copy
    return
}
proc overwritten {} {
    set saved [HTTP::uri]
    set copy $saved
    set copy /replacement
    log local0. $copy
    return
}
proc returned {} {
    set saved [HTTP::path]
    set copy $saved
    log local0. $copy
    return $copy
}
when HTTP_REQUEST {
    call logs
}"#;
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--json",
            "--enable",
            "IRULE3003",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let diagnostics = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array");
    let findings: Vec<_> = diagnostics
        .iter()
        .filter(|item| item["code"] == "IRULE3102")
        .map(|item| item["line"].as_u64().expect("line number"))
        .collect();
    assert_eq!(findings, [10, 17, 23, 30], "{report}");
    assert!(
        diagnostics
            .iter()
            .any(|item| item["code"] == "IRULE3003" && item["line"] == 5),
        "{report}"
    );
}

#[test]
fn irule3103_marks_each_inline_path_inside_nested_query_substitutions() {
    let source = r#"when HTTP_REQUEST {
    set direct [URI::query [HTTP::path] mode]
    set note {😀}; set nested [string tolower [URI::query [HTTP::path] mode]]
    if {[string equal [URI::query [HTTP::path] mode] test]} { return }
    set pair [list [URI::query [HTTP::path] first] [URI::query [HTTP::path -normalized] second]]
    log local0. [URI::query [HTTP::path]]
    set braced {[URI::query [HTTP::path] mode]}
    set multi [string tolower [URI::query [HTTP::path] mode]; HTTP::method]
    if {0 && [string equal [URI::query [HTTP::path] mode] test]} { return }
    set saved [HTTP::path]
    set copied [string tolower [URI::query $unknown mode]]
    set escaped "\[URI::query \[HTTP::path\] mode\]"
    set adjacent [list [URI::query [HTTP::path] mode] {one}two]
    set dynamic [string tolower [URI::query [HTTP::path] [error missing]]]
    set incomplete [list [URI::query [HTTP::path] mode] $arr(missing]
}"#;
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("SARIF");
    let mut regions: Vec<_> = report["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["ruleId"] == "IRULE3103")
        .flat_map(|item| item["locations"].as_array().unwrap())
        .map(|location| {
            let region = &location["physicalLocation"]["region"];
            (
                region["startLine"].as_u64().unwrap(),
                region["startColumn"].as_u64().unwrap(),
                region["endColumn"].as_u64().unwrap(),
            )
        })
        .collect();
    regions.sort_unstable();
    let expected: Vec<_> = [
        (2, "[HTTP::path]"),
        (3, "[HTTP::path]"),
        (4, "[HTTP::path]"),
        (5, "[HTTP::path]"),
        (5, "[HTTP::path -normalized]"),
        (6, "[HTTP::path]"),
        (13, "[HTTP::path]"),
    ]
    .into_iter()
    .map(|(number, getter)| {
        let line = source.lines().nth(number - 1).unwrap();
        let offset = line.find(getter).unwrap();
        let start = u64::try_from(line[..offset].encode_utf16().count() + 1).unwrap();
        let end = start + u64::try_from(getter.len()).unwrap();
        (u64::try_from(number).unwrap(), start, end)
    })
    .collect();
    assert_eq!(regions, expected, "{report}");
}

#[test]
fn saved_path_queries_use_reaching_values_inside_read_only_strings() {
    let source = r"when HTTP_REQUEST {
    set saved [HTTP::path -normalized]
    set note {😀}; set nested [string tolower [URI::query ${saved} mode]]
    if {[string equal [string toupper [URI::query $saved]] TEST]} { return }
    set alias $saved
    set alias [string compare {mode} [URI::query $alias mode]]
    set changed [string equal [set saved /new?mode=test] [URI::query $saved mode]]
    if {0 && [string equal [URI::query $saved mode] test]} { return }
    set literal [string tolower {[URI::query $saved mode]}]
    set whole [HTTP::uri]
    set supplied [string tolower [URI::query $whole mode]]
    set early_error [string equal $missing [URI::query $alias mode]]
    set index [string is integer -failindex saved [URI::query $saved mode]]
}";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("SARIF");
    let results = report["runs"][0]["results"].as_array().unwrap();
    let mut findings: Vec<_> = results
        .iter()
        .filter(|item| item["ruleId"] == "IRULE3103")
        .collect();
    findings.sort_by_key(|item| {
        item["locations"][0]["physicalLocation"]["region"]["startLine"].as_u64()
    });
    let expected = [
        (3, "${saved}", "[HTTP::uri -normalized]"),
        (4, "$saved", "[HTTP::query -normalized]"),
        (6, "$alias", "[HTTP::uri -normalized]"),
    ];
    assert_eq!(findings.len(), expected.len(), "{report}");
    for (item, (line_number, word, accessor)) in findings.into_iter().zip(expected) {
        let line = source.lines().nth(line_number - 1).unwrap();
        let start = line[..line.find(word).unwrap()].encode_utf16().count() + 1;
        let region = &item["locations"][0]["physicalLocation"]["region"];
        assert_eq!(region["startLine"], line_number, "{report}");
        assert_eq!(region["startColumn"], start, "{report}");
        assert_eq!(region["endColumn"], start + word.len(), "{report}");
        assert!(
            item["message"]["text"].as_str().unwrap().contains(accessor),
            "{report}"
        );
    }
}

#[test]
fn saved_path_queries_in_literal_lists_preserve_snapshot_ranges() {
    let source = r"when HTTP_REQUEST {
    set saved [HTTP::path -normalized]
    set note {😀}; set row [::list mode [URI::query ${saved} mode] {request snapshot}]
    set row [list [URI::query $saved] query]
    if {[list query [URI::query $saved]] ne {}} { return }
    set literal [list {[URI::query $saved mode]}]
    set early_error [list $missing [URI::query $saved mode]]
    set dynamic [list {*}$fields [URI::query $saved mode]]
    if {0 && [list mode [URI::query $saved mode]] ne {}} { return }
    set whole [HTTP::uri -normalized]
    set provided [list mode [URI::query $whole mode]]
    set changed [list [set saved /new?mode=test] [URI::query $saved mode]]
}";
    let findings = uri_findings(source, "IRULE3103");
    let expected = [
        (3, "${saved}", "[HTTP::uri -normalized]"),
        (4, "$saved", "[HTTP::query -normalized]"),
        (5, "$saved", "[HTTP::query -normalized]"),
    ];
    assert_eq!(findings.len(), expected.len(), "{findings:?}");
    for ((line, start, end, message), (line_number, word, accessor)) in
        findings.iter().zip(expected)
    {
        let text = source.lines().nth(line_number - 1).unwrap();
        let expected_start = text[..text.find(word).unwrap()].encode_utf16().count() + 1;
        assert_eq!(
            (*line, *start, *end),
            (line_number, expected_start, expected_start + word.len()),
            "{findings:?}"
        );
        assert!(message.contains(accessor), "{findings:?}");
    }
}

#[test]
fn saved_path_queries_in_lists_require_builtin_bindings() {
    for binding in [
        "proc ::list {args} { return {} }",
        "proc ::URI::query {args} { return {} }",
    ] {
        let source = format!(
            "{binding}\nwhen HTTP_REQUEST {{\n    set saved [HTTP::path -normalized]\n    set row [::list mode [::URI::query $saved mode]]\n}}"
        );
        let findings = uri_findings(&source, "IRULE3103");
        assert!(findings.is_empty(), "{findings:?}");
    }
}

/// Every body an event can hold is read, whatever surrounds or fills it.
#[test]
fn uri_checks_reach_every_kind_of_body() {
    const CALL: &str = "[URI::query [HTTP::path] m]";
    for statement in [
        "while {1} { set r @; break }",
        "for {set i 0} {$i < 2} {incr i} { set r @ }",
        "foreach a {1 2} { set r @ }",
        "catch { set r @ }",
        "catch { set r @ } err",
        "switch [HTTP::method] { GET { set r @ } }",
        "switch $m { GET { set r @ } }",
        "switch -exact -- $m { GET { set r @ } }",
        "switch -- $m [string tolower A] { set r @ }",
        "expr $x; set r @",
        "expr $x; if {1} { set r @ }",
        "if {1 +} { set q 1 }; if {$z} { set r @ }",
        "if {$z} { set n {é}; set r @ }",
        "if {$z} { set n {😀}; set r @ }",
        "foreach a {1 2} { set n {😀}; set r @ }",
        "switch $m { GET { set n {😀}; set r @ } }",
        "if {$z} { log local0. \\\n hi; set r @ }",
        "switch $m { GET { log local0. \\\n hi; set r @ } }",
        "if {$z} { set n ${a b}; log local0. \\\n hi; set r @ }",
    ] {
        let source = format!(
            "when HTTP_REQUEST {{\n{}\n}}\n",
            statement.replace('@', CALL)
        );
        let findings = uri_findings(&source, "IRULE3103");
        assert_eq!(findings.len(), 1, "{statement}: {findings:?}");
    }
}

/// `$m` may be `-exact`, which makes `GET` the value and the body a list of
/// patterns, so the last word is not known to be a script.
#[test]
fn an_unmarked_switch_value_leaves_the_last_word_unread() {
    let source = "when HTTP_REQUEST {\nswitch $m GET { set r [URI::query [HTTP::path] m] }\n}\n";
    assert_eq!(uri_findings(source, "IRULE3103"), []);
}

/// The text report prints a procedure's finding once.
#[test]
fn procedure_findings_are_printed_once() {
    let source = "proc p {} {\n  set a [HTTP::uri]\n  expr $a\n}\n";
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--dialect", "f5-irules", "--source", source])
        .env(
            "XDG_CONFIG_HOME",
            std::env::temp_dir().join("tcl-uri-accessors-no-config"),
        )
        .output()
        .expect("run tcl diag");
    let text = String::from_utf8(output.stdout).expect("UTF-8 report");
    assert_eq!(text.matches(" T100 ").count(), 1, "{text}");
}

/// A pattern or separator may be saved in a variable first, and a branch that
/// never runs does not hide what the other one stored.
#[test]
fn uri_checks_follow_constants_and_branches_that_run() {
    for (body, expected) in [
        ("set sep ?\nset parts [split [HTTP::uri] $sep]", 1),
        (
            "set sep ?\nset copy $sep\nset parts [split [HTTP::uri] $copy]",
            1,
        ),
        ("set p /api/*\nset out [string match $p [HTTP::uri]]", 1),
        ("set p /api\nif {[HTTP::uri] starts_with $p} { set x 1 }", 1),
        (
            "set p /api\nappend p [HTTP::host]\nif {[HTTP::uri] starts_with $p} { set x 1 }",
            0,
        ),
        (
            "set sep ?\nif {[HTTP::method] eq {GET}} { set sep x }\nset parts [split [HTTP::uri] $sep]",
            0,
        ),
        (
            "if {1} { set u [HTTP::uri] }\nset out [string match /api/* $u]",
            1,
        ),
        (
            "if {[HTTP::method] eq {GET}} { set u [HTTP::uri] } else { set u /other }\nset out [string match /api/* $u]",
            0,
        ),
    ] {
        let source = format!("when HTTP_REQUEST {{\n{body}\n}}\n");
        let findings = uri_findings(&source, "IRULE3103");
        assert_eq!(findings.len(), expected, "{body}: {findings:?}");
    }
}

/// Tcl 8.4's regular expressions read every hex digit after `\x`, so `\x03f`
/// is a question mark.
#[test]
fn irule3103_reads_hex_escapes_as_tcl_8_4_does() {
    let lines = |pattern: &str| {
        let source = format!("when HTTP_REQUEST {{\n    regexp {{{pattern}}} [HTTP::uri]\n}}");
        uri_findings(&source, "IRULE3103")
            .into_iter()
            .map(|finding| finding.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(lines(r"^/api/\x041/"), [2]);
    assert!(lines(r"^/api/\x03f/").is_empty());
}
