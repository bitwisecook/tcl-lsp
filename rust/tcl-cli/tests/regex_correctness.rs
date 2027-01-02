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

/// Runs `tcl` with `args` on `source` and returns what it prints.
fn rewritten(args: &[&str], source: &str) -> String {
    let result = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(args)
        .args(["--source", source])
        .output()
        .expect("run tcl");
    assert!(result.status.success(), "{result:?}");
    String::from_utf8(result.stdout).expect("rewritten Tcl")
}

/// Each search of `-all` starts a new subject where it resumes (#3500).
#[test]
fn opt_folds_resumed_searches_with_the_release_subject_start() {
    let source = "puts [regexp -all {\\Aa} aaa]\nputs [regsub -all {\\ma} aaa X]";
    for (dialect, count, text) in [
        ("tcl8.4", "puts 3", "puts XXX"),
        ("tcl8.5", "puts 3", "puts XXX"),
        ("tcl9.1", "puts 3", "puts XXX"),
    ] {
        let output = rewritten(&["opt", "--profile", "full", "--dialect", dialect], source);
        assert!(output.contains(count), "{dialect}: {output}");
        assert!(output.contains(text), "{dialect}: {output}");
    }
}

/// 8.6.18 and 9.0.4 start a new subject; 8.6.19 and 9.0.5 keep the first one
/// and try an empty match at the end. So no rewrite for 8.6, 9.0 or no one
/// release may hold either answer (#3839).
#[test]
fn rewrites_keep_searches_that_patch_releases_answer_differently() {
    let forms = [
        "puts [regexp -all {\\Aa} aaa]",
        "puts [regexp -all -inline {\\Aa} aaa]",
        "puts [regexp -all -inline -indices {\\ma} aaa]",
        "puts [regexp -all -start 1 {\\ya} aaa]",
        "puts [regexp -all {} abc]",
        "puts [regexp -all {x*} abc]",
        "puts [regexp -all {a|$} aba]",
        "puts [regsub -all {\\Aa} aaa X]",
        "puts [regsub -all {\\ma} aaa X]",
        "if {[regexp -all {\\Aa} aaa] == 1} {puts one} else {puts more}",
    ];
    for dialect in ["tcl8.6", "tk", "tcl9.0", "tcl"] {
        for form in forms {
            for command in [
                &["opt", "--profile", "full"][..],
                &["minify", "--aggressive"],
            ] {
                let args = [command, &["--dialect", dialect]].concat();
                let output = rewritten(&args, form);
                let call =
                    &form[form.find("[reg").expect("a call")..=form.find(']').expect("its end")];
                assert!(output.contains(call), "{args:?} {form}: {output}");
            }
        }
    }
}

#[test]
fn opt_folds_searches_that_patch_releases_answer_alike() {
    for (form, folded) in [
        ("puts [regexp -all a banana]", "puts 3"),
        ("puts [regexp -all -inline {an} banana]", "puts {an an}"),
        ("puts [regexp {\\Aa} aaa]", "puts 1"),
        ("puts [regexp -all {\\Ab} aaa]", "puts 0"),
        ("puts [regexp -all {} {}]", "puts 1"),
        ("puts [regsub -all a banana o]", "puts bonono"),
        ("puts [regsub -all {$} abc X]", "puts abcX"),
        ("puts [regsub -all {} abc X]", "puts XaXbXc"),
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            let output = rewritten(&["opt", "--profile", "full", "--dialect", dialect], form);
            assert!(output.contains(folded), "{dialect} {form}: {output}");
        }
    }
}

/// 8.6.19 reads characters that older 8.6 releases do not know.
#[test]
fn opt_keeps_characters_that_patch_releases_class_differently() {
    let optimised = |dialect: &str, form: &str| {
        rewritten(
            &[
                "opt",
                "--profile",
                "full",
                "--dialect",
                dialect,
                "--source-encoding",
                "utf-8",
            ],
            form,
        )
    };
    for form in [
        "puts [regexp {\\w} \\u0558]",
        "puts [regexp {[[:alpha:]]} \\u058B]",
        "puts [regexp -nocase \\uA7DD \\u0277]",
        "puts [regexp -nocase {[\\uA7DC-\\uA7DE]} \\u0277]",
        "puts [regsub {\\w} \\u209D x]",
        "switch -regexp \\u0558 {{\\w} {puts w} default {puts n}}",
        "switch -nocase \\uA7DD \\u0277 {puts w} default {puts n}",
    ] {
        let kept = optimised("tcl8.6", form);
        assert!(kept.contains(form), "{form}: {kept}");
    }
    for (form, folded) in [
        ("puts [regexp {\\w} \\u00E9]", "puts 1"),
        ("puts [regexp -nocase \\u0416 \\u0436]", "puts 1"),
        ("puts [regsub {\\w} \\u4E2D x]", "puts x"),
    ] {
        let output = optimised("tcl8.6", form);
        assert!(output.contains(folded), "{form}: {output}");
    }
}

/// A command pack's fold runs on 8.6.19 and stands for every 8.6.
#[test]
fn opt_keeps_a_pack_fold_that_patch_releases_answer_differently() {
    let dir = tempfile::tempdir().expect("a directory");
    let packs = dir.path().join(".tcl-lsp");
    std::fs::create_dir(&packs).expect("pack directory");
    std::fs::write(
        packs.join("tally.tclspec"),
        r"speclib tally 1 {
    command tally::count {
        arity 2
        const_fold -inputs {words} {words ctx} {
            fold [regexp -all [lindex $words 0] [lindex $words 1]]
        }
    }
    command tally::pinned {
        arity 2
        const_fold_versioned -inputs {words tcl-version} {words ctx} {
            fold [regexp -all [lindex $words 0] [lindex $words 1]]
        }
    }
}
",
    )
    .expect("write the pack");
    let result = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .current_dir(dir.path())
        .args(["opt", "--profile", "full", "--dialect", "tcl8.6"])
        .args([
            "--source",
            "puts [tally::count {\\Aa} aaa]\nputs [tally::count {b|$} ab]\nputs [tally::count a banana]\n\
             puts [tally::pinned {\\Aa} aaa]\nputs [tally::pinned a banana]",
        ])
        .output()
        .expect("run tcl opt");
    assert!(result.status.success(), "{result:?}");
    let output = String::from_utf8(result.stdout).expect("optimised Tcl");
    for kept in [
        "puts [tally::count {\\Aa} aaa]",
        "puts [tally::count {b|$} ab]",
        "puts [tally::pinned {\\Aa} aaa]",
    ] {
        assert!(output.contains(kept), "{kept}: {output}");
    }
    assert_eq!(output.matches("puts 3\n").count(), 2, "{output}");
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

/// `clock scan -base` differs between 8.5's patch releases.
#[test]
fn rewrites_keep_clock_commands() {
    for form in [
        "puts [clock scan 12:00 -base 0 -gmt 1]",
        "puts [clock scan 7 -format %d -base 1000000 -gmt 1]",
        "puts [clock add 0 1 day -gmt 1]",
    ] {
        let output = rewritten(&["opt", "--profile", "full", "--dialect", "tcl8.5"], form);
        assert!(output.contains(form), "{form}: {output}");
    }
}

/// The engine took `\W` past a newline with `-line`, and `[[:upper:]]` for
/// letters alone with `-nocase`, and `opt` wrote both answers.
#[test]
fn opt_folds_class_searches_as_tcl_answers_them() {
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for (form, folded) in [
            (r#"puts [regexp -line -- {\W} "a\nb"]"#, "puts 0"),
            (r#"puts [regexp -linestop -- {a\D} "a\nb"]"#, "puts 0"),
            (r#"puts [regexp -- {(?n)a\D} "a\nb"]"#, "puts 0"),
            (r#"puts [regexp -- {a\D} "a\nb"]"#, "puts 1"),
            (
                "puts [regsub -all -nocase -- {[[:upper:]]+} ba1-x X]",
                "puts X-X",
            ),
            ("puts [regsub -all -- {[[:lower:]]+} ba1-x X]", "puts X1-X"),
        ] {
            let output = rewritten(&["opt", "--profile", "full", "--dialect", dialect], form);
            assert!(output.contains(folded), "{dialect} {form}: {output}");
        }
    }
}
