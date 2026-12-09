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

use std::io::Write;
use std::process::{Command, Stdio};

const CONFIG: &str = r"#TMSH-VERSION: 21.1.0.1
ltm pool /Common/backend {
    members {
        /Common/192.0.2.7:8081 { address 192.0.2.7 }
        /Common/192.0.2.7:8080 { address 192.0.2.7 }
    }
}
ltm rule /Common/pinned {
    when HTTP_REQUEST { pool /Common/backend member 192.0.2.7 8081 }
    when LB_FAILED { catch {LB::reselect} }
}
ltm virtual /Common/frontend {
    ip-protocol tcp
    profiles { /Common/http { } /Common/tcp { } }
    rules { /Common/pinned }
}
";
fn reselection_findings(source: &str) -> Vec<serde_json::Value> {
    bigip_findings(source, "BIGIP6046")
}

fn bigip_findings(source: &str, code: &str) -> Vec<serde_json::Value> {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            "f5-bigip",
            "--source",
            source,
        ])
        .env(
            "XDG_CONFIG_HOME",
            std::env::temp_dir().join("tcl-sarif-no-config"),
        )
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    report["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["ruleId"] == code)
        .cloned()
        .collect()
}

const QUEUE: &str = "LB::reselect pool /Common/backend member 192.0.2.7 8080";
const PORT: &str = "[lindex [LB::server] 2] == 8080";

fn config_with_failure(body: &str) -> String {
    CONFIG.replace("catch {LB::reselect}", body)
}

fn assert_member_read_range(source: &str) {
    assert_member_read_range_as(source, "LB::server");
}

fn assert_member_read_range_as(source: &str, read: &str) {
    let rows = bigip_findings(source, "BIGIP6047");
    let [row] = rows.as_slice() else {
        panic!("expected one queued selection finding, got {rows:?} for {source}");
    };
    let region = &row["locations"][0]["physicalLocation"]["region"];
    let (line_number, line) = source
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(read))
        .unwrap();
    let byte = line.find(read).unwrap();
    let start = line[..byte].encode_utf16().count() + 1;
    assert_eq!(region["startLine"], line_number + 1);
    assert_eq!(region["startColumn"], start);
    assert_eq!(region["endColumn"], start + read.encode_utf16().count());
    let message = row["message"]["text"].as_str().unwrap();
    assert!(
        message.contains("LB::server read in LB_FAILED"),
        "{message}"
    );
}

#[test]
fn sarif_reports_typed_selected_member_fields_only_when_the_field_changed() {
    let active_port = config_with_failure(&format!(
        "{QUEUE}; if {{[LB::server port] == 8080}} {{return}}"
    ));
    assert_member_read_range_as(&active_port, "LB::server port");
    let saved_port = config_with_failure(&format!(
        "{QUEUE}; set selected_port [LB::server port]; if {{$selected_port == 8080}} {{return}}"
    ));
    assert_member_read_range_as(&saved_port, "LB::server port");

    for body in [
        format!("{QUEUE}; if {{[LB::server pool] eq {{/Common/backend}}}} {{return}}"),
        format!("{QUEUE}; if {{[LB::server addr] eq {{192.0.2.7}}}} {{return}}"),
    ] {
        assert_no_member_read(&config_with_failure(&body));
    }

    // Same pool, different address, same port: only the address getter is
    // informative about the changed member tuple.
    let two_addresses = CONFIG.replace(
        "        /Common/192.0.2.7:8080 { address 192.0.2.7 }",
        "        /Common/192.0.2.7:8080 { address 192.0.2.7 }\n        /Common/192.0.2.8:8080 { address 192.0.2.8 }",
    );
    let cross_address = two_addresses.replace("member 192.0.2.7 8081", "member 192.0.2.7 8080");
    let cross_address = cross_address.replace(
        "catch {LB::reselect}",
        "LB::reselect pool /Common/backend member 192.0.2.8 8080; if {[LB::server addr] eq {192.0.2.8}} {return}",
    );
    assert_member_read_range_as(&cross_address, "LB::server addr");
    assert_no_member_read(&cross_address.replace("LB::server addr", "LB::server port"));

    // A different pool with the same address and a changed port is measured
    // too; the pool getter distinguishes the queued target.
    let cross_pool = CONFIG.replace(
        "ltm rule /Common/pinned {",
        "ltm pool /Common/alternate { members { /Common/192.0.2.7:8080 { address 192.0.2.7 } } }\nltm rule /Common/pinned {",
    );
    let cross_pool = cross_pool.replace(
        "catch {LB::reselect}",
        "LB::reselect pool /Common/alternate member 192.0.2.7 8080; if {[LB::server pool] eq {/Common/alternate}} {return}",
    );
    assert_member_read_range_as(&cross_pool, "LB::server pool");
}

fn assert_no_member_read(source: &str) {
    assert!(bigip_findings(source, "BIGIP6047").is_empty(), "{source}");
}

#[test]
fn sarif_reports_a_member_read_before_queued_reselection_takes_effect() {
    const TUPLE: &str = "[LB::server] eq {/Common/backend 192.0.2.7 8080}";
    for comparison in [PORT, TUPLE, "8080 == [lindex [LB::server] 2]"] {
        let source = config_with_failure(&format!("{QUEUE}; if {{{comparison}}} {{return}}"));
        assert_member_read_range(&source);
    }

    let selected = config_with_failure(&format!("{QUEUE}; if {{{PORT}}} {{return}}"));
    for control in [
        config_with_failure(&format!("{QUEUE}; log local0. [LB::server]")),
        config_with_failure(&format!("catch {{{QUEUE}}}; if {{{PORT}}} {{return}}")),
        config_with_failure(&format!(
            "{QUEUE}; node 192.0.2.7 8081; if {{{PORT}}} {{return}}"
        )),
        config_with_failure(&format!("if {{{PORT}}} {{return}}; {QUEUE}")),
        selected.replace("== 8080", "== 8081"),
        selected.replace(
            "8080; if {[lindex [LB::server] 2] == 8080",
            "8082; if {[lindex [LB::server] 2] == 8082",
        ),
        selected.replace("21.1.0.1", "21.0.0"),
    ] {
        assert_no_member_read(&control);
    }
}

#[test]
fn sarif_follows_successful_caught_reselection_before_reading_the_member() {
    let capture_status = format!("set rc [catch {{{QUEUE}}} result]");
    let nested = format!("{capture_status}; if {{$rc == 0}} {{if {{{PORT}}} {{return}}}}");
    let short_circuit = format!("{capture_status}; if {{$rc == 0 && {PORT}}} {{return}}");
    let saved = format!(
        "{capture_status}; if {{$rc == 0}} {{set selected [LB::server]\n        if {{$selected eq {{/Common/backend 192.0.2.7 8080}}}} {{return}}}}"
    );
    for body in [&nested, &short_circuit, &saved] {
        assert_member_read_range(&config_with_failure(body));
    }
    assert_member_read_range(&config_with_failure(&nested.replace("} result]", "}]")));

    for body in [
        nested.replace("$rc == 0", "$rc != 0"),
        nested.replace("$rc == 0", "$result == 0"),
        nested.replace("} result]", "} result opts]"),
        nested.replace("} result]", "} result(x)]"),
        nested.replace(&format!("{QUEUE}}}"), &format!("{QUEUE}; error failed}}")),
        nested.replace("8080", "8082"),
        nested.replace("; if {$rc", "; set rc 0; if {$rc"),
        short_circuit.replace("&&", "||"),
        format!("{capture_status}; if {{{PORT} && $rc == 0}} {{return}}"),
    ] {
        assert_no_member_read(&config_with_failure(&body));
    }
}

#[test]
fn sarif_marks_the_original_saved_member_read() {
    let tuple = format!(
        "{QUEUE}; set selected [LB::server]\n        if {{$selected eq {{/Common/backend 192.0.2.7 8080}}}} {{return}}"
    );
    let projected = format!(
        "{QUEUE}; set selected [LB::server]\n        if {{[lindex $selected 2] == 8080}} {{return}}"
    );
    let port = format!(
        "{QUEUE}; set port [lindex [LB::server] 2]\n        if {{8080 == $port}} {{return}}"
    );
    for body in [&tuple, &projected, &port] {
        let source = config_with_failure(body).replace(
            "when LB_FAILED",
            "when CLIENT_ACCEPTED { set note {😀} }; when LB_FAILED",
        );
        assert_member_read_range(&source);
    }

    for body in [
        tuple.replace("$selected", "$other"),
        tuple.replace(
            "if {$selected",
            "set selected {/Common/backend 192.0.2.7 8080}; if {$selected",
        ),
        tuple.replace("[LB::server]", "[LB::server port]"),
        projected.replace("$selected 2", "{$selected} 2"),
        projected.replace("$selected 2", "$selected 1"),
        port.replace("8080 == $port", "8081 == $port"),
        format!("set port [lindex [LB::server] 2]; {QUEUE}; if {{$port == 8080}} {{return}}"),
    ] {
        assert_no_member_read(&config_with_failure(&body));
    }
}

fn assert_reselection_range(source: &str) {
    let rows = reselection_findings(source);
    let [row] = rows.as_slice() else {
        panic!("expected one reselection finding, got {rows:?}");
    };
    let region = &row["locations"][0]["physicalLocation"]["region"];
    let (line_number, line) = source
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("LB::reselect"))
        .unwrap();
    let byte = line.find("LB::reselect").unwrap();
    let start = line[..byte].encode_utf16().count() + 1;
    assert_eq!(region["startLine"], line_number + 1);
    assert_eq!(region["startColumn"], start);
    assert_eq!(region["endColumn"], start + "LB::reselect".len());
    let message = row["message"]["text"].as_str().unwrap();
    assert!(message.contains("/Common/frontend"), "{message}");
    assert!(message.contains("192.0.2.7:8081"), "{message}");
}

#[test]
fn sarif_reports_the_bare_reselection_of_a_known_pinned_member() {
    assert_reselection_range(CONFIG);
    assert_reselection_range(&CONFIG.replace("catch {LB::reselect}", "LB::reselect"));
    for (from, to) in [
        ("21.1.0.1", "21.0.0"),
        ("member 192.0.2.7 8081", "member 192.0.2.7 8082"),
        ("catch {LB::reselect}", "LB::reselect pool /Common/backend"),
        ("catch {LB::reselect}", "node 192.0.2.7 8080; LB::reselect"),
        (
            "rules { /Common/pinned }",
            "rules { /Common/pinned /Common/other }",
        ),
        ("/Common/http { } ", ""),
        (
            "ip-protocol tcp",
            "ip-protocol tcp\n    persist { /Common/source_addr { default yes } }",
        ),
        (
            "ltm virtual /Common/frontend",
            "ltm profile http /Common/http { }\nltm virtual /Common/frontend",
        ),
    ] {
        assert!(
            reselection_findings(&CONFIG.replace(from, to)).is_empty(),
            "{from} → {to}"
        );
    }
}

#[test]
fn sarif_proves_reselection_with_known_guards_and_local_setup() {
    let guarded = CONFIG
        .replace(
            "when HTTP_REQUEST { pool /Common/backend member 192.0.2.7 8081 }",
            "when CLIENT_ACCEPTED { set observed accepted }\n    when HTTP_REQUEST { set enabled 1; if {$enabled != 0} {pool /Common/backend member 192.0.2.7 8081}; set observed request }\n    when LB_SELECTED { set observed selected }",
        )
        .replace(
            "catch {LB::reselect}",
            "set guard 0; if {$guard == 0} { set note {😀}; set rc [catch {LB::reselect} result] }",
        );
    assert_reselection_range(&guarded);
    assert_reselection_range(&guarded.replace("set guard 0; if", "set guard {0}; if"));
    for (from, to) in [
        ("set enabled 1;", "set enabled 0;"),
        ("set guard 0; if", "set guard 0; set guard 1; if"),
        ("set guard 0; if", "if"),
        ("set observed selected", "node 192.0.2.7 8080"),
        ("set observed request", "set observed [HTTP::path]"),
        (
            "set rc [catch {LB::reselect} result]",
            "set rc [catch {LB::reselect} ::result]",
        ),
    ] {
        assert!(
            reselection_findings(&guarded.replace(from, to)).is_empty(),
            "{from} → {to}"
        );
    }
    let captured_result = CONFIG.replace(
        "catch {LB::reselect}",
        "set guard 0; catch {LB::reselect} guard; if {$guard != 0} {node 192.0.2.7 8080}",
    );
    assert!(
        reselection_findings(&captured_result).is_empty(),
        "{captured_result}"
    );
    let carried_guard = guarded
        .replace("set observed accepted", "set guard 0")
        .replace("set guard 0; if", "if");
    assert!(
        reselection_findings(&carried_guard).is_empty(),
        "{carried_guard}"
    );
}

#[test]
fn stdin_sarif_preserves_real_suppression_and_named_artifact() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--show-suppressed",
            "--stdin-name",
            "source file.tcl",
            "--path-prefix",
            "project",
            "-",
        ])
        .env(
            "XDG_CONFIG_HOME",
            std::env::temp_dir().join("tcl-sarif-no-config"),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"# tcl-lsp: disable=E208\n# noqa: W210\nputs $y\nregexp {prefix(} test\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    assert_eq!(report["version"], "2.1.0");
    let rows = report["runs"][0]["results"].as_array().unwrap();
    let finding = rows.iter().find(|row| row["ruleId"] == "W210").unwrap();
    assert_eq!(finding["suppressions"][0]["kind"], "inSource");
    assert_eq!(
        finding["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "project/source%20file.tcl"
    );
    let region = &finding["locations"][0]["physicalLocation"]["region"];
    assert_eq!(region["startLine"], 3);
    assert!(region["endColumn"].as_u64().unwrap() > region["startColumn"].as_u64().unwrap());
    let syntax = rows.iter().find(|row| row["ruleId"] == "E208").unwrap();
    assert_eq!(syntax["suppressions"][0]["kind"], "inSource");
    assert_eq!(syntax["suppressions"][0]["justification"], "file-directive");
    let region = &syntax["locations"][0]["physicalLocation"]["region"];
    assert_eq!(region["startLine"], 4);
    assert_eq!(region["startColumn"], 15);
    assert_eq!(region["endColumn"], 16);
}

#[test]
fn sarif_exports_distinct_safe_regex_edits_inside_bigip_rules() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/rewrite {
    when HTTP_REQUEST {
        set note {😀}; if {[HTTP::path] matches_regex {^/api/}} {}; if {[HTTP::path] matches_regex {^/api/}} {}
        # noqa: IRULE2101
        if {[HTTP::path] matches_regex {^/private/}} {}
    }
}
";
    let mut child = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--format",
            "sarif",
            "--enable",
            "IRULE2101",
            "--show-suppressed",
            "--dialect",
            "f5-bigip",
            "--stdin-name",
            "policy file.conf",
            "--path-prefix",
            "project",
            "-",
        ])
        .env(
            "XDG_CONFIG_HOME",
            std::env::temp_dir().join("tcl-sarif-no-config"),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let run = &report["runs"][0];
    assert_eq!(run["columnKind"], "utf16CodeUnits");
    let findings: Vec<_> = run["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["ruleId"] == "IRULE2101")
        .collect();
    let [first, second, suppressed] = findings.as_slice() else {
        panic!("expected two editable findings and one suppressed finding: {findings:?}");
    };
    let line = source.lines().nth(3).unwrap();
    let original = "matches_regex {^/api/}";
    for (finding, offset) in [first, second]
        .into_iter()
        .zip(line.match_indices(original).map(|(offset, _)| offset))
    {
        assert_eq!(finding["locations"].as_array().unwrap().len(), 1);
        let fix = &finding["fixes"][0];
        assert_eq!(
            fix["description"]["text"],
            "Replace 'matches_regex' with 'starts_with'"
        );
        let change = &fix["artifactChanges"][0];
        assert_eq!(
            change["artifactLocation"]["uri"],
            "project/policy%20file.conf"
        );
        let replacement = &change["replacements"][0];
        assert_eq!(
            replacement["insertedContent"]["text"],
            "starts_with {/api/}"
        );
        let region = &replacement["deletedRegion"];
        let start = line[..offset].encode_utf16().count() + 1;
        assert_eq!(region["startLine"], 4);
        assert_eq!(region["endLine"], 4);
        assert_eq!(region["startColumn"], start);
        assert_eq!(region["endColumn"], start + original.len());
    }
    assert_eq!(suppressed["suppressions"][0]["kind"], "inSource");
    assert!(suppressed.get("fixes").is_none());
}
