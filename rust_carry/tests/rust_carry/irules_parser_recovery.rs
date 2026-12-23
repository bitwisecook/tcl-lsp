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

fn diagnose(source: &str) -> Vec<serde_json::Value> {
    let result = Command::new(env!("CARGO_BIN_EXE_tcl"))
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
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("diag JSON");
    report[0]["diagnostics"]
        .as_array()
        .expect("diagnostic rows")
        .clone()
}

#[test]
fn i_rules_reports_literal_expression_syntax_in_substitutions() {
    let rows = diagnose(
        r#"when RULE_INIT {
    set static::a [expr {1 +}]
    if {1 in {1 2}} {set static::a 0}
    if {"abc" starts_with "ab"} {set static::a 1}
    set static::a [expr $static::dynamic]
    set static::a [expr {1 2}]
}"#,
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
        r"when RULE_INIT {
    if {1}
    # This line terminates the command on BIG-IP.
    {set static::a 1}
    if {1}

    {set} static::a 2
    set static::a [expr {2 +}]
}",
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
        r"when RULE_INIT {
    set static::a 0
    if {1}
    set static::a [expr {1 +}]
",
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
        r"when RULE_INIT {
    if
    set static::a [expr {1 +}]
}",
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
        r"when RULE_INIT {
    set static::a [expr {1 +}
    set static::b [expr {2 +}]
}",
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
        r"proc {custom label} {} {return}
when RULE_INIT {
    if {1}

    {custom label}
    while {0}

    {set static::a 1}
}",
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
