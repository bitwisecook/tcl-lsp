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
fn opt_keeps_regsub_starts_outside_the_shared_integer_range() {
    let source = "puts [regsub -start 2147483648 . abc X]\nputs [regsub -start 1 . abc X]";
    let result = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "opt",
            "--profile",
            "full",
            "--dialect",
            "tcl",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl opt");
    assert!(result.status.success(), "{result:?}");
    let output = String::from_utf8(result.stdout).expect("optimised Tcl");
    assert!(
        output.contains("puts [regsub -start 2147483648 . abc X]"),
        "{output}"
    );
    assert!(output.contains("puts aXc"), "{output}");
}

/// Each search of `-all` starts a new subject where it resumes, except in
/// 8.6.19 and 9.0.5, which keep the first one (#3500).
#[test]
fn opt_folds_resumed_searches_with_the_release_subject_start() {
    let source = "puts [regexp -all {\\Aa} aaa]\nputs [regsub -all {\\ma} aaa X]";
    for (dialect, count, text) in [
        ("tcl8.4", "puts 3", "puts XXX"),
        ("tcl8.5", "puts 3", "puts XXX"),
        ("tcl8.6", "puts 1", "puts Xaa"),
        ("tcl9.0", "puts 1", "puts Xaa"),
        ("tcl9.1", "puts 3", "puts XXX"),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args(["opt", "--profile", "full", "--dialect", dialect])
            .args(["--source", source])
            .output()
            .expect("run tcl opt");
        assert!(result.status.success(), "{result:?}");
        let output = String::from_utf8(result.stdout).expect("optimised Tcl");
        assert!(output.contains(count), "{dialect}: {output}");
        assert!(output.contains(text), "{dialect}: {output}");
    }
}

#[test]
fn diag_places_regex_correctness_findings_on_the_responsible_tokens() {
    let source = r#"regexp {éa^|good} $subject
regexp {(?:start||end)} $subject
regexp {(?n)\n^line$\n} $subject
regexp {x\^|[|]} $subject
regexp {x*^|good} $subject
regsub {(a){0}(b)} $subject {left\1right-\2}
regsub {(a)|(b)} $subject {\2}
regexp -about {start|}
switch -regexp $subject {
    {^pre} -
    {x$} {puts first}
    {^prefix$|^suffix$} {puts shadowed}
    {^prelude$|^else$} {puts possible}
    default {puts miss}
}
switch -regexp -- $subject {api} {puts first} {^api$} {puts shadowed}
switch -regexp -nocase -- $subject {api} {puts first} {^API$} {puts possible}
switch -regexp -- $subject {^api$} {puts first} {api} {puts possible}
regexp "alpha\u005e|ok" $subject
regexp {(?n)[^\n]^line} $subject
switch -regexp $unknown {api} {puts first} {^api$} {puts possible}"#;

    let result = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--json", "--dialect", "tcl9.0", "--source", source])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("diag JSON");
    let rows: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostic rows")
        .iter()
        .filter_map(|entry| {
            let code = entry["code"].as_str()?;
            matches!(code, "W317" | "W318" | "W319" | "W320")
                .then(|| (code, entry["line"].as_u64(), entry["column"].as_u64()))
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("W318", Some(1), Some(11)),
            ("W319", Some(2), Some(18)),
            ("W317", Some(6), Some(34)),
            ("W320", Some(12), Some(6)),
            ("W320", Some(16), Some(48)),
            ("W318", Some(19), Some(14)),
            ("W318", Some(20), Some(18)),
        ],
        "{report}"
    );
}

#[test]
fn diag_checks_ordered_switch_patterns_with_nested_regex_choices() {
    let source = r"switch -regexp $subject {
    {^/api/health$} {puts health}
    {^/api/metrics$} {puts metrics}
    {^/api/(?:health|metrics)$} {puts shadowed}
    {^/api/(?:health|version)$} {puts possible}
}";
    let result = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--json", "--dialect", "tcl9.0", "--source", source])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("diag JSON");
    let rows: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostic rows")
        .iter()
        .filter(|entry| entry["code"] == "W320")
        .map(|entry| (entry["line"].as_u64(), entry["column"].as_u64()))
        .collect();
    assert_eq!(rows, [(Some(4), Some(6))], "{report}");
}

#[test]
fn diag_projects_a_unique_reaching_regex_literal() {
    let source = r"proc examples {choice subject} {
    set seed {a^|other}
    if {$choice} { set pattern $seed } else { set pattern ${seed} }
    regsub -- $pattern $subject replacement
    if {$choice} { set ambiguous {b^|other} } else { set ambiguous {b^|other} }
    regexp $ambiguous $subject
    set dynamic [lindex $subject 0]
    regexp $dynamic $subject
    set use_suppressed {c^|other}
    # noqa: W318
    regexp $use_suppressed $subject
    # noqa: W318
    set definition_suppressed {d^|other}
    regexp $definition_suppressed $subject
}";
    let result = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "diag",
            "--json",
            "--show-suppressed",
            "--dialect",
            "tcl9.0",
            "--source",
            source,
        ])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("diag JSON");
    let rows: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostic rows")
        .iter()
        .filter(|entry| entry["code"] == "W318")
        .map(|entry| (entry["line"].as_u64(), entry["column"].as_u64()))
        .collect();
    assert_eq!(rows, [(Some(2), Some(16)), (Some(6), Some(12))], "{report}");
    let suppressed: Vec<_> = report[0]["suppressed"]
        .as_array()
        .expect("suppressed rows")
        .iter()
        .filter(|entry| entry["code"] == "W318")
        .map(|entry| {
            (
                entry["line"].as_u64(),
                entry["column"].as_u64(),
                entry["reason"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        suppressed,
        [
            (Some(11), Some(12), Some("inline-directive")),
            (Some(13), Some(33), Some("inline-directive")),
        ],
        "{report}"
    );
}

#[test]
fn diag_places_invalid_collating_names_on_the_name() {
    let source = r#"regexp {é[[.bogus.]]} x
regexp {é[[=bogus=]]} x
regexp {é[a-[.bogus.]]} x
regexp "é\[\[.\u0062ogus.\]\]" x"#;
    let result = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--json", "--dialect", "tcl9.0", "--source", source])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("diag JSON");
    let rows: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostic rows")
        .iter()
        .filter(|entry| entry["code"] == "E208")
        .map(|entry| (entry["line"].as_u64(), entry["column"].as_u64()))
        .collect();
    assert_eq!(
        rows,
        [
            (Some(1), Some(13)),
            (Some(2), Some(13)),
            (Some(3), Some(15)),
            (Some(4), Some(15))
        ],
        "{report}"
    );
}
