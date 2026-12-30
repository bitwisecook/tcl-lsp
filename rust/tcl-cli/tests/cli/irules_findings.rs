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

//! iRules findings of `tcl diag` and `tcl explore`: recovery after a broken
//! command, expression syntax, source limits and repeated decoding.

use super::*;
use serde_json::Value;

fn rows(args: &[&str]) -> Vec<Value> {
    let report: Value = serde_json::from_slice(&run_tcl_allow_failure(args)).expect("diag JSON");
    report[0]["diagnostics"]
        .as_array()
        .expect("diagnostic rows")
        .clone()
}

fn diagnose(dialect: &str, source: &str, options: &[&str]) -> Vec<Value> {
    let mut args = vec!["diag", "--json", "--dialect", dialect, "--source", source];
    args.extend(options);
    rows(&args)
}

fn about_arity_findings(dialect: &str) -> Vec<String> {
    diagnose(
        dialect,
        "regexp -about {abc}\nregexp -about {abc} subject\n",
        &[],
    )
    .iter()
    .filter(|row| row["code"] == "W152")
    .map(|row| row["message"].as_str().unwrap().to_owned())
    .collect()
}

#[test]
fn i_rules_reports_literal_expression_syntax_in_substitutions() {
    let rows = diagnose(
        "f5-irules",
        r#"when RULE_INIT {
    set static::a [expr {1 +}]
    if {1 in {1 2}} {set static::a 0}
    if {"abc" starts_with "ab"} {set static::a 1}
    set static::a [expr $static::dynamic]
    set static::a [expr {1 2}]
}"#,
        &[],
    );
    let syntax: Vec<_> = rows
        .iter()
        .filter(|row| row["code"] == "E209")
        .map(|row| (row["line"].as_u64(), row["column"].as_u64()))
        .collect();
    assert_eq!(
        syntax,
        [(Some(2), Some(28)), (Some(6), Some(28))],
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|row| row["code"] == "W003" && row["line"] == 3)
    );
}

#[test]
fn i_rules_reports_a_detached_body_and_accepts_a_braced_head() {
    let rows = diagnose(
        "f5-irules",
        r"when RULE_INIT {
    if {1}
    # This line terminates the command on BIG-IP.
    {set static::a 1}
    if {1}

    {set} static::a 2
    set static::a [expr {2 +}]
}",
        &[],
    );
    assert!(
        rows.iter().any(|row| {
            row["line"] == 4
                && row["message"]
                    .as_str()
                    .is_some_and(|message| message.contains("Detached braced script body"))
        }),
        "{rows:?}"
    );
    assert!(
        !rows
            .iter()
            .any(|row| row["line"] == 4 && row["code"] == "W123"),
        "{rows:?}"
    );
    assert!(
        !rows.iter().any(|row| {
            row["line"] == 7 && matches!(row["code"].as_str(), Some("E004" | "W123"))
        }),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|row| row["line"] == 8
            && row["code"] == "E209"
            && row["message"] == "missing operand"),
        "{rows:?}"
    );
}

#[test]
fn i_rules_keeps_text_inside_unclosed_braces_out_of_the_top_level() {
    let rows = diagnose(
        "f5-irules",
        r"when RULE_INIT {
    set static::a 0
    if {1}
    set static::a [expr {1 +}]
",
        &[],
    );
    assert!(rows.iter().any(|row| row["code"] == "E203"), "{rows:?}");
    assert!(
        !rows
            .iter()
            .any(|row| row["code"] == "IRULE5007" || row["code"] == "E209"),
        "{rows:?}"
    );
}

#[test]
fn i_rules_continues_after_a_truncated_command() {
    let rows = diagnose(
        "f5-irules",
        r"when RULE_INIT {
    if
    set static::a [expr {1 +}]
}",
        &[],
    );
    assert!(
        rows.iter()
            .any(|row| row["code"] == "E004" && row["line"] == 2),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|row| row["code"] == "E209" && row["line"] == 3),
        "{rows:?}"
    );
}

#[test]
fn i_rules_continues_after_a_missing_substitution_closer() {
    let rows = diagnose(
        "f5-irules",
        r"when RULE_INIT {
    set static::a [expr {1 +}
    set static::b [expr {2 +}]
}",
        &[],
    );
    assert!(
        rows.iter()
            .any(|row| row["code"] == "E201" && row["line"] == 2),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|row| row["code"] == "E209" && row["line"] == 3),
        "{rows:?}"
    );
}

#[test]
fn i_rules_keeps_known_braced_names_and_recognises_required_script_arguments() {
    let rows = diagnose(
        "f5-irules",
        r"proc {custom label} {} {return}
when RULE_INIT {
    if {1}

    {custom label}
    while {0}

    {set static::a 1}
}",
        &[],
    );
    let detached: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["message"]
                .as_str()
                .is_some_and(|message| message.contains("Detached braced script body"))
        })
        .collect();
    assert_eq!(detached.len(), 1, "{rows:?}");
    assert_eq!(detached[0]["line"], 8, "{rows:?}");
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

#[test]
fn diag_irules_regex_operator_and_switch_style() {
    let source = "when HTTP_REQUEST {
    if {[HTTP::host] matches_regex {prefix(}} { return }
    switch -- [HTTP::path] /one { return }
    set path /two
    switch -- [HTTP::path] $path { return }
    switch -- [HTTP::path] { /three { return } }
}";
    let normal = diagnose("f5-irules", source, &[]);
    assert!(
        normal
            .iter()
            .any(|row| row["code"] == "E208" && row["line"] == 2),
        "{normal:?}"
    );
    assert!(
        !normal.iter().any(|row| row["code"] == "IRULE2102"),
        "{normal:?}"
    );
    let style: Vec<_> = diagnose("f5-irules", source, &["--enable", "IRULE2102"])
        .iter()
        .filter(|row| row["code"] == "IRULE2102")
        .map(|row| row["line"].as_u64().unwrap())
        .collect();
    assert_eq!(style, [3, 5]);
}

#[test]
fn the_source_size_limit_marks_the_first_excess_character() {
    let scratch = Scratch::new("irule-source-size");
    let body = format!("# {}\n", "a".repeat(65_517));
    let unicode_body = format!("# {}😀\n", "a".repeat(65_513));
    for (source, expected) in [
        (body.clone(), None),
        (body + "# extra\n", Some((2, 1))),
        (unicode_body.clone(), None),
        (unicode_body + "# extra\n", Some((2, 1))),
        (format!("# {}😀\n", "a".repeat(65_517)), Some((1, 65_520))),
    ] {
        let path = scratch.0.join("sized.irule");
        std::fs::write(&path, source).unwrap();
        let found = rows(&["diag", "--json", path.to_str().unwrap()])
            .iter()
            .find(|row| row["code"] == "IRULE2201")
            .map(|row| {
                (
                    row["line"].as_u64().unwrap(),
                    row["column"].as_u64().unwrap(),
                )
            });
        assert_eq!(found, expected);
    }
}

#[test]
fn explore_irules_flow_reports_repeated_decode_sites() {
    let source = "proc audit {} { set saved [HTTP::uri]; log local0. $saved; return }\n\
when HTTP_REQUEST {\n    log local0. [HTTP::query]\n    set uri [HTTP::uri]\n    set snapshot $uri\n    set first [URI::decode $uri]\n    set unrelated green\n    set second [URI::decode $uri]\n    set third [URI::decode $snapshot]\n}\n";
    let out = run_tcl_allow_failure(&[
        "explore",
        "--source",
        source,
        "--json",
        "--dialect",
        "f5-irules",
    ]);
    let value: serde_json::Value = serde_json::from_slice(&out).expect("explore JSON");
    let flow = value["irulesFlow"].as_array().expect("irulesFlow array");
    assert_eq!(value["stats"]["irulesFlowWarnings"], flow.len());

    let decode: Vec<_> = flow.iter().filter(|w| w["code"] == "IRULE4006").collect();
    assert_eq!(decode.len(), 2, "{flow:?}");
    for (finding, line, column) in [(decode[0], 7, 16), (decode[1], 8, 15)] {
        assert_eq!(finding["severity"], "info");
        assert_eq!(finding["range"]["startLine"], line);
        assert_eq!(finding["range"]["startCol"], column);
        assert_eq!(finding["range"]["endCol"], column + 11);
    }
}

#[test]
fn advisories_name_the_covered_forms_and_records() {
    let rows = diagnose(
        "f5-irules",
        "proc PEM::subscriber {} {}
when MR_INGRESS {
    PSC::ip_address
    MR::message {route}
    MR::message clone
    MR::message $operation
    if {[GENERICMESSAGE::route]} { DNS::scrape }
    call PEM::subscriber
}
",
        &[],
    );
    let found: Vec<_> = rows
        .iter()
        .filter(|row| row["code"] == "IRULE2005")
        .map(|row| {
            let message = row["message"].as_str().unwrap();
            let record = ["K000163939", "K000163940", "K000163941", "K000163945"]
                .into_iter()
                .find(|article| message.contains(article));
            (row["line"].as_u64().unwrap(), record.unwrap_or(message))
        })
        .collect();
    assert_eq!(
        found,
        [
            (3, "K000163939"),
            (4, "K000163940"),
            (7, "K000163941"),
            (7, "K000163945"),
        ]
    );
}

#[test]
fn a_store_read_later_in_the_event_or_in_another_event_is_used() {
    let source = "when CLIENT_ACCEPTED {
    set k 5
    set m [IP::client_addr]
}
when HTTP_REQUEST {
    set a [HTTP::uri]
    set b x$a
    if {$k > 3} { HTTP::header insert X $b$m }
}
";
    let rows = diagnose("f5-irules", source, &[]);
    assert!(
        rows.iter().all(|row| !["W210", "W211", "W220"]
            .iter()
            .any(|code| row["code"] == *code)),
        "{rows:?}"
    );
}

#[test]
fn ordinary_commands_before_a_response_keep_the_flow_checks() {
    let codes = |line: &str, rest: &str| {
        let source = format!("when HTTP_REQUEST {{\n{line}\n{rest}\n}}");
        diagnose("f5-irules", &source, &[])
            .iter()
            .filter_map(|row| row["code"].as_str().map(str::to_owned))
            .filter(|code| ["IRULE1201", "IRULE1202", "IRULE5002"].contains(&code.as_str()))
            .collect::<Vec<_>>()
    };
    for line in [
        "set a 0",
        "incr a",
        "set n [expr {$b + 1}]",
        "expr {$b + 1}",
        "switch -glob [HTTP::uri] { a* { set a 1 } }",
        "foreach x $list { set y $x }",
        "if {$b} { foreach x $list {} }",
        "catch { set b 1 } err",
        "set d [class match [HTTP::uri] equals names]",
        "after 10",
    ] {
        assert_eq!(
            codes(line, "HTTP::respond 403\nHTTP::uri"),
            ["IRULE1201"],
            "{line}"
        );
        assert_eq!(
            codes(line, "HTTP::respond 403\nHTTP::respond 200"),
            ["IRULE1202"],
            "{line}"
        );
        assert_eq!(codes(line, "drop"), ["IRULE5002"], "{line}");
    }
    assert_eq!(
        codes("foreach x [HTTP::respond 200] {}", "HTTP::uri"),
        ["IRULE1201"]
    );
}
