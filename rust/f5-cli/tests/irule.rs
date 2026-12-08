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

//! Behavioural tests for the `f5 irule` verb group.
//!
//! Runs the built `f5-query` binary against committed `.irule` / `.conf`
//! fixtures and asserts exit codes and error/usage text for cases that don't
//! depend on comparing full stdout against a captured golden file (input
//! validation and `--help` for every sub). Self-contained: no external tool
//! runs at test time.
//!
//! `pgo` (profile-guided branch-reorder suggestions) is deliberately absent
//! from the `irule` command surface — see the module doc on
//! `f5-cli/src/commands/irule.rs` — so `pgo_is_not_a_known_subcommand`
//! pins that it is genuinely gone rather than silently reappearing.

use std::path::PathBuf;
use std::process::Command;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn fixture(name: &str) -> String {
    fixtures_dir().join(name).to_string_lossy().into_owned()
}

/// Run `f5-query <args…>`; return `(code, stdout, stderr)`.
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

#[test]
fn extract_rejects_standalone_irule() {
    // Contract: extract only consumes configs.
    let (code, _out, stderr) = run(&[
        "irule",
        "extract",
        &fixture("irule-sample.irule"),
        "/tmp/_x",
    ]);
    assert_eq!(code, 2);
    assert!(
        stderr.contains("extract only accepts bigip.conf / SCF / UCS"),
        "stderr: {stderr}"
    );
}

/// `.irules` is the long spelling the dialect catalogue owns and every
/// editor registers, so this command's three suffix lists must recognise it
/// too, alongside `.irul` and `.irule`: `foo.irules` must be recognised as a
/// standalone iRule rather than have `extract` try to parse it as a BIG-IP
/// configuration instead.
#[test]
fn extract_rejects_the_long_irules_spelling_too() {
    let (code, _out, stderr) = run(&[
        "irule",
        "extract",
        &fixture("irule-sample.irules"),
        "/tmp/_x",
    ]);
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(
        stderr.contains("extract only accepts bigip.conf / SCF / UCS"),
        "stderr: {stderr}"
    );
    assert!(
        stderr.contains("irule-sample.irules"),
        "the refusal must name the file it refused; stderr: {stderr}"
    );
}

#[test]
fn no_input_errors_exit_2() {
    let (code, _out, stderr) = run(&["irule", "format"]);
    assert_eq!(code, 2);
    assert_eq!(
        stderr,
        "error: no input provided; pass files, --source, or `-` for stdin\n"
    );
}

/// The source every dialect assertion below formats: TMM accepts the `}{`
/// ghost separator (`if {expr}{body}`), stock Tcl does not.
const GHOST_SEPARATOR_IRULE: &str =
    "when HTTP_REQUEST {\n    if { 1 }{\n        pool p\n    }\n}\n";

#[test]
fn format_resolves_the_irules_profile_for_its_dialect() {
    // `f5 irule format` — the primary non-editor entry point for formatting
    // iRules — must resolve the lexer grammar from the dialect, not just
    // `FormatterConfig::default()`: a formatter that never saw `--dialect`
    // would tokenise with the Tcl 9 lexer and leave `}{` unsplit, whereas
    // the resolved profile carries the lexer grammar, so the default
    // dialect (f5-irules) splits it.
    let (code, out, stderr) = run(&["irule", "format", "--source", GHOST_SEPARATOR_IRULE]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(out.contains("} {"), "stdout: {out}");
    assert!(!out.contains("}{"), "stdout: {out}");
}

#[test]
fn format_accepts_both_irules_dialect_spellings() {
    // `irules` / `tcl-irule` are aliases of the canonical `f5-irules`, and
    // profile resolution canonicalises them, so all three format alike.
    for dialect in ["f5-irules", "irules", "tcl-irule"] {
        let (code, out, stderr) = run(&[
            "irule",
            "format",
            "--dialect",
            dialect,
            "--source",
            GHOST_SEPARATOR_IRULE,
        ]);
        assert_eq!(code, 0, "{dialect} stderr: {stderr}");
        assert!(out.contains("} {"), "{dialect} stdout: {out}");
        assert!(!out.contains("}{"), "{dialect} stdout: {out}");
    }
}

#[test]
fn format_under_a_core_tcl_dialect_leaves_the_ghost_separator_alone() {
    // The control half: `}{` is an iRules rule, not a Tcl one, so asking for a
    // core release must not synthesise the separator — proving the output
    // above comes from the resolved dialect and not from a hardcoded rewrite.
    let (code, out, stderr) = run(&[
        "irule",
        "format",
        "--dialect",
        "tcl9.0",
        "--source",
        GHOST_SEPARATOR_IRULE,
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(out.contains("}{"), "stdout: {out}");
}

#[test]
fn lint_clean_input_no_findings() {
    // A config / standalone iRule with no issues prints the no-findings line
    // and exits 0.
    let (code, out, _) = run(&[
        "irule",
        "lint",
        "--source",
        "when CLIENT_ACCEPTED { return }",
    ]);
    assert_eq!(code, 0);
    assert_eq!(out, "validate: no findings\n");
}

#[test]
fn lint_failure_threshold_keeps_printing_findings() {
    let args = [
        "irule",
        "lint",
        "--json",
        "--source",
        "when HTTP_REQUEST { set p [HTTP::path] }",
    ];
    let (default, all, _) = run(&args);
    let (errors_only, same, _) = run(&[args.as_slice(), &["--fail-on", "error"]].concat());
    assert_eq!(default, 1);
    assert_eq!(errors_only, 0);
    assert_eq!(all, same);
    let filtered = [args.as_slice(), &["--severity", "error"]].concat();
    let (default_filtered, shown, _) = run(&filtered);
    let (strict, same_shown, _) = run(&[filtered.as_slice(), &["--fail-on", "warning"]].concat());
    assert_eq!(default_filtered, 0);
    assert_eq!(strict, 1);
    assert_eq!(shown, same_shown);
    let output: serde_json::Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(output["summary"]["total"], 0);
}

#[test]
fn lint_shares_source_codes_and_suppression_with_model_checks() {
    let rules = "when BODY_TEST_UNKNOWN { return }\nwhen HTTP_REQUEST { # café\n}\n";
    let path = std::env::temp_dir().join(format!(
        "f5-irule-source-policy-{}.conf",
        std::process::id()
    ));
    for suppress in [false, true] {
        let directive = if suppress {
            "# tcl-lsp: disable=IRULE1002,W108\n"
        } else {
            ""
        };
        let script = format!("{directive}{rules}");
        let config = format!("ltm rule /Common/source_policy {{\n{script}}}\n");
        std::fs::write(&path, config).expect("write config");
        let standalone = run(&["irule", "lint", "--json", "--source", &script]);
        let embedded = run(&["irule", "lint", "--json", path.to_str().unwrap()]);
        std::fs::remove_file(&path).expect("remove config");
        for (status, output, err) in [standalone, embedded] {
            assert_eq!(status, i32::from(!suppress), "{output} {err}");
            let json: serde_json::Value = serde_json::from_str(&output).unwrap();
            let findings = json["findings"].as_array().unwrap();
            for diagnostic in ["IRULE1002", "W108"] {
                let matches: Vec<_> = findings
                    .iter()
                    .filter(|row| row["ruleId"] == diagnostic)
                    .collect();
                assert_eq!(matches.len(), usize::from(!suppress), "{output}");
                if let Some(finding) = matches.first() {
                    assert!(finding["line"].is_number(), "{output}");
                }
            }
            assert!(
                findings
                    .iter()
                    .any(|row| row["ruleId"] == "irule-empty-when"),
                "{output}"
            );
            assert!(
                !findings
                    .iter()
                    .any(|row| row["ruleId"] == "irule-unknown-event"),
                "{output}"
            );
        }
    }
}

#[test]
fn lint_audits_source_directives_and_retains_positions() {
    let config = "gtm rule /Common/dns {\n    # tcl-lsp: disable=E208\n    when DNS_REQUEST {\n        # noqa: W123\n        project_unknown_command\n        regexp {prefix(} test\n    }\n}\n";
    let path = std::env::temp_dir().join(format!("f5-irule-audit-{}.conf", std::process::id()));
    std::fs::write(&path, config).unwrap();
    let input = path.to_str().unwrap();
    let json_args = ["irule", "lint", "--json", "--fail-on", "warning", input];
    let (status, shown, stderr) = run(&json_args);
    let (suppressed_status, output, error) =
        run(&[json_args.as_slice(), &["--show-suppressed"]].concat());
    assert_eq!(status, 0, "{shown} {stderr}");
    assert_eq!(suppressed_status, status, "{output} {error}");
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
    let default: serde_json::Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(report["findings"], default["findings"]);
    let suppressed = report["suppressed"].as_array().unwrap();
    for (code, line, reason) in [
        ("W123", 5, "inline-directive"),
        ("E208", 6, "file-directive"),
    ] {
        let row = suppressed.iter().find(|row| row["ruleId"] == code).unwrap();
        assert_eq!(row["line"], line, "{row}");
        assert_eq!(row["reason"], reason, "{row}");
    }

    let (status, output, error) = run(&[
        json_args.as_slice(),
        &["--ignore-source-suppressions", "--disable", "W123"],
    ]
    .concat());
    assert_eq!(status, 1, "{output} {error}");
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
    let findings = report["findings"].as_array().unwrap();
    let syntax = findings.iter().find(|row| row["ruleId"] == "E208").unwrap();
    assert_eq!(syntax["line"], 6);
    assert!(!findings.iter().any(|row| row["ruleId"] == "W123"));

    let (status, output, error) = run(&[
        "irule",
        "lint",
        "--format",
        "sarif",
        "--show-suppressed",
        input,
    ]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(status, 0, "{output} {error}");
    let sarif: serde_json::Value = serde_json::from_str(&output).unwrap();
    let rows = sarif["runs"][0]["results"].as_array().unwrap();
    let syntax = rows.iter().find(|row| row["ruleId"] == "E208").unwrap();
    assert_eq!(syntax["suppressions"][0]["kind"], "inSource");
    assert_eq!(syntax["suppressions"][0]["justification"], "file-directive");
    assert_eq!(
        syntax["locations"][0]["physicalLocation"]["region"]["startLine"],
        6,
    );
    let (status, _, _) = run(&["irule", "lint", "--fail-on", "error", input]);
    assert_eq!(
        status, 2,
        "a missing input must have a distinct exit status"
    );
}

#[test]
fn lint_discovers_directories_and_custom_extensions_in_order() {
    let root = std::env::temp_dir().join(format!("f5-irule-discovery-{}", std::process::id()));
    let entries = [
        "explicit.irule",
        "batch/b.custom",
        "batch/a.CUSTOM",
        "batch/sub/c.custom",
        "batch/ordinary.irule",
        "extra/d.custom",
    ];
    for relative in entries {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "when HTTP_REQUEST { regexp {prefix(} test }").unwrap();
    }
    let explicit = root.join(entries[0]);
    let batch = root.join("batch");
    let first_custom = root.join(entries[2]);
    let extra = root.join("extra");
    let args = [
        "irule",
        "lint",
        "--json",
        "--fail-on",
        "error",
        "--extension",
        ".CUSTOM",
        explicit.to_str().unwrap(),
        batch.to_str().unwrap(),
        first_custom.to_str().unwrap(),
        extra.to_str().unwrap(),
    ];
    let (status, output, error) = run(&args);
    let (shallow_status, shallow, shallow_error) =
        run(&[args.as_slice(), &["--no-recursive"]].concat());
    std::fs::remove_dir_all(root).unwrap();
    for (status, output, error, names) in [
        (
            status,
            output,
            error,
            vec![
                "explicit.irule",
                "a.CUSTOM",
                "b.custom",
                "c.custom",
                "d.custom",
            ],
        ),
        (
            shallow_status,
            shallow,
            shallow_error,
            vec!["explicit.irule", "a.CUSTOM", "b.custom", "d.custom"],
        ),
    ] {
        assert_eq!(status, 1, "{output} {error}");
        let json: serde_json::Value = serde_json::from_str(&output).unwrap();
        let files: Vec<_> = json["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["ruleId"] == "E208")
            .map(|row| row["source"].as_str().unwrap().rsplit('/').next().unwrap())
            .collect();
        assert_eq!(files, names);
    }
}

#[test]
fn lint_unresolved_expression_function_uses_measured_bigip_evidence() {
    let name = "SomeInvalidOperator";
    let expression = "        set note {😀}; set value [expr {SomeInvalidOperator()}]";
    let prefix = expression.split_once(name).unwrap().0;
    let column = prefix.encode_utf16().count() + 1;
    let path = std::env::temp_dir().join(format!(
        "f5-irule-expression-functions-{}.conf",
        std::process::id()
    ));
    for (target, measured) in [("21.1.0.1", true), ("17.1.0.1", false)] {
        let source = format!(
            "#TMSH-VERSION: {target}\nltm rule /Common/math {{\n    when HTTP_REQUEST {{\n{expression}\n        set known [expr {{abs(1)}}]\n        set collision [expr {{set(1)}}]\n        catch {{set value [expr {{sin(0.0)}}]}} result\n    }}\n}}\n"
        );
        std::fs::write(&path, &source).unwrap();
        let (_, output, stderr) = run(&["irule", "lint", "--json", path.to_str().unwrap()]);
        std::fs::remove_file(&path).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&output).unwrap_or_else(|_| panic!("{output} {stderr}"));
        let findings: Vec<_> = json["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["ruleId"] == "W123")
            .collect();
        let [finding, collision, ..] = findings.as_slice() else {
            panic!("{target}: {output} {stderr}");
        };
        assert_eq!(findings.len(), 2 + usize::from(measured), "{output}");
        let message = finding["message"].as_str().unwrap();
        assert!(message.starts_with(&format!("Unknown expression math function '{name}'.")));
        assert_eq!(message.contains("during rule load"), measured, "{message}");
        assert_eq!(
            message.contains("caught calls loaded"),
            measured,
            "{message}"
        );
        assert_eq!(finding["line"], 4);
        assert_eq!(finding["column"], column);
        assert_eq!(finding["endColumn"], column + name.len());
        assert_eq!(collision["line"], 6);
        assert!(
            collision["message"]
                .as_str()
                .unwrap()
                .starts_with("Unknown expression math function 'set'.")
        );
        if measured {
            let unavailable = findings[2];
            let column = source.lines().nth(6).unwrap().find("sin(").unwrap() + 1;
            assert_eq!(unavailable["line"], 7);
            assert_eq!(unavailable["column"], column);
            assert_eq!(unavailable["endColumn"], column + 3);
            assert!(unavailable["message"].as_str().unwrap().contains(
                "unavailable at evaluation inside catch on BIG-IP 21.1.0.1 build 0.0.26"
            ));
        }
    }
}

#[test]
fn lint_scopes_measured_math_findings_to_gtm_handlers_and_release() {
    let path = std::env::temp_dir().join(format!("f5-irule-gtm-math-{}.conf", std::process::id()));
    for (release, measured) in [("21.1.0.1", true), ("17.1.0.1", false)] {
        let source = format!(
            "#TMSH-VERSION: {release}
gtm rule /Common/dns {{
    proc helper {{}} {{ set value [expr {{sin(0.0)}}] }}
    when DNS_REQUEST {{
        set value [expr {{sin(0.0)}}]
        set value [expr {{ceil(2.25)}}]
        set value [expr {{abs(-2) + double(2) + int(2.75) + rand() + round(2.75) + srand(1) + wide(2)}}]
    }}
    when LB_SELECTED {{
        if {{sin(0.0) == 0.0}} {{ set value true }}
        set value [expr {{set(1)}}]
        set value [expr {{some_other_math_function(1)}}]
    }}
}}
ltm rule /Common/local {{
    when CLIENT_ACCEPTED {{ set value [expr {{ceil(2.25)}}] }}
}}
"
        );
        std::fs::write(&path, source).unwrap();
        let (_, output, stderr) = run(&["irule", "lint", "--json", path.to_str().unwrap()]);
        std::fs::remove_file(&path).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&output).unwrap_or_else(|_| panic!("{output} {stderr}"));
        let math: Vec<_> = json["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["ruleId"] == "W123")
            .map(|row| {
                (
                    row["line"].as_u64().unwrap(),
                    row["message"].as_str().unwrap(),
                )
            })
            .collect();
        let gtm: Vec<_> = math
            .iter()
            .filter(|(_, message)| message.contains("A GTM probe on BIG-IP 21.1.0.1 build 0.0.26"))
            .map(|(line, message)| (*line, message.rsplit_once(" in ").unwrap().1))
            .collect();
        if measured {
            assert_eq!(
                gtm,
                [
                    (5, "DNS_REQUEST."),
                    (10, "LB_SELECTED."),
                    (11, "LB_SELECTED.")
                ],
                "{output}"
            );
        } else {
            assert!(gtm.is_empty(), "{output}");
        }
        assert_eq!(
            math.iter().map(|(line, _)| *line).collect::<Vec<_>>(),
            if measured {
                vec![5, 10, 11, 12, 16]
            } else {
                vec![11, 12]
            },
            "{output}"
        );
        assert!(
            math.iter()
                .all(|(_, message)| !message.contains("during rule load")),
            "{output}"
        );
    }
}

#[test]
fn lint_rule_init_separates_load_and_runtime_outcomes_on_the_measured_release() {
    let path = std::env::temp_dir().join(format!("f5-irule-init-{}.conf", std::process::id()));
    let tcp = "        set note {😀}; catch {TCP::collect 4} result";
    let column = tcp
        .split_once("TCP::collect")
        .unwrap()
        .0
        .encode_utf16()
        .count()
        + 1;
    for (header, expected) in [
        ("#TMSH-VERSION: 21.1.0.1\n", 2),
        ("#TMSH-VERSION: 21.1.0.0\n", 0),
        ("", 0),
    ] {
        let source = format!(
            "{header}ltm rule /Common/init {{\n    when RULE_INIT {{\n{tcp}\n        catch {{HTTP::uri}} result\n        catch {{TCP::collect 3}} result\n    }}\n}}\n"
        );
        std::fs::write(&path, source).unwrap();
        let (_, output, stderr) = run(&["irule", "lint", "--json", path.to_str().unwrap()]);
        std::fs::remove_file(&path).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&output).unwrap_or_else(|_| panic!("{output} {stderr}"));
        let found: Vec<_> = json["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| {
                row["ruleId"] == "IRULE1001"
                    && row["message"]
                        .as_str()
                        .is_some_and(|message| message.contains("0.0.26"))
            })
            .collect();
        assert_eq!(found.len(), expected, "{header}{output}");
        if let [tcp, http] = found.as_slice() {
            assert_eq!(tcp["line"], 4);
            assert_eq!(tcp["column"], column);
            assert_eq!(tcp["endColumn"], column + "TCP::collect".len());
            let tcp_message = tcp["message"].as_str().unwrap();
            let http_message = http["message"].as_str().unwrap();
            assert!(tcp_message.contains("Operation not supported"));
            assert!(tcp_message.contains("without"));
            assert!(http_message.contains("Invalid context"));
            assert!(http_message.contains("mcpd"));
        }
    }
}

#[test]
fn lint_advisories_match_forms_and_confirmed_builds() {
    let source = r"ltm rule /Common/advisories {
    when MR_INGRESS {
        PSC::ip_address
        MR::message {route}
        MR::message clone
        MR::message $operation
        GENERICMESSAGE::route
        DNS::scrape
        PEM::subscriber
    }
}
";
    let path =
        std::env::temp_dir().join(format!("f5-irule-advisories-{}.conf", std::process::id()));
    let expected = [
        (4, "CVE-2026-120285", "K000163939"),
        (5, "CVE-2026-120292", "K000163940"),
        (8, "CVE-2026-116953", "K000163941"),
        (9, "CVE-2026-120722", "K000163945"),
        (10, "CVE-2026-121805", "K000163946"),
    ];
    for (target, severity) in [
        ("21.1.0.1", Some("warning")),
        ("21.1.0.4", Some("info")),
        ("21.1.0.4.0.19.3", None),
    ] {
        std::fs::write(&path, format!("#TMSH-VERSION: {target}\n{source}")).unwrap();
        let (_, output, err) = run(&["irule", "lint", "--json", path.to_str().unwrap()]);
        std::fs::remove_file(&path).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&output).unwrap_or_else(|_| panic!("{output} {err}"));
        let findings: Vec<_> = json["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["ruleId"] == "IRULE2005")
            .collect();
        if let Some(severity) = severity {
            assert_eq!(findings.len(), expected.len(), "{target} {output}");
            for (finding, (line, cve, article)) in findings.into_iter().zip(expected) {
                assert_eq!(finding["severity"], severity, "{finding}");
                assert_eq!(finding["line"], line, "{finding}");
                let message = finding["message"].as_str().unwrap();
                assert!(
                    message.contains(cve) && message.contains(article),
                    "{message}"
                );
            }
        } else {
            assert!(findings.is_empty(), "{target} {output}");
        }
    }
}

#[test]
fn lint_gtm_dns_getter_events_and_regex_sources() {
    let source = r"#TMSH-VERSION: 21.1.0.1
gtm rule /Common/dns {
    when DNS_REQUEST {
        if {[DNS::question name] matches_regex {^api.example.com$}} {}
        regexp {^api\.example\.com$} [DNS::rrname]
    }
    when LB_SELECTED {
        set qname [DNS::rrname]
        set copy $qname
        regexp {^api.example.com$} $copy
        regexp {^api.example.com$} [DNS::question name]
        regexp {^api.example.com$} [wideip name]
        regexp {^api\.example\.test.:8080$} [DNS::rrname]
    }
}
ltm rule /Common/dns_ltm {
    when DNS_REQUEST { regexp {^api.example.com$} [DNS::question name] }
}
";
    let path = std::env::temp_dir().join(format!("f5-irule-gtm-qname-{}.conf", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let (_, output, stderr) = run(&["irule", "lint", "--json", path.to_str().unwrap()]);
    std::fs::remove_file(&path).unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&output).unwrap_or_else(|_| panic!("{output} {stderr}"));
    let findings = json["findings"].as_array().unwrap();
    let mut dots: Vec<_> = findings
        .iter()
        .filter(|row| row["ruleId"] == "W316")
        .map(|row| {
            assert_eq!(row["fullPath"], "/Common/dns");
            assert_eq!(row["line"], row["endLine"]);
            let column = row["column"].as_u64().unwrap();
            assert_eq!(row["endColumn"], column + 1);
            (row["line"].as_u64().unwrap(), column)
        })
        .collect();
    dots.sort_unstable();
    let expected = [4, 10]
        .into_iter()
        .flat_map(|line| {
            source
                .lines()
                .nth(line - 1)
                .unwrap()
                .match_indices('.')
                .map(move |(column, _)| (line as u64, (column + 1) as u64))
        })
        .collect::<Vec<_>>();
    assert_eq!(dots, expected, "{output}");

    let runtime: Vec<_> = findings
        .iter()
        .filter(|row| {
            row["ruleId"] == "IRULE1001"
                && row["message"]
                    .as_str()
                    .unwrap()
                    .contains("fails at runtime")
        })
        .collect();
    let [finding] = runtime.as_slice() else {
        panic!("expected one measured runtime finding: {output}");
    };
    assert_eq!(finding["fullPath"], "/Common/dns");
    assert_eq!(finding["line"], 11);
    let message = finding["message"].as_str().unwrap();
    assert!(
        message.contains("loads") && message.contains("0.0.26"),
        "{output}"
    );
    assert!(
        !findings.iter().any(|row| {
            row["ruleId"] == "W123" && row["message"].as_str().unwrap().contains("DNS::rrname")
        }),
        "{output}"
    );
}

#[test]
fn lint_positions_nested_regexes_in_ltm_and_gtm_rules() {
    let prefix = "ltm virtual /Common/vs { }";
    let ltm = "ltm rule /Common/ltm {\n    when HTTP_REQUEST {\n        set found [regexp {prefix(} test]\n    }\n}";
    let gtm = "gtm rule gtm {\n    when DNS_REQUEST {\n        set found [regexp {before[} test]\n    }\n}";
    let path = std::env::temp_dir().join(format!("f5-irule-lint-{}.conf", std::process::id()));
    let location = path.to_str().unwrap();
    for (source, expected_paths, expected_lines) in [
        (format!("{prefix}\n{gtm}\n"), vec!["/Common/gtm"], vec![4]),
        (
            format!("{prefix}\n{ltm}\n{gtm}\n"),
            vec!["/Common/ltm", "/Common/gtm"],
            vec![4, 9],
        ),
    ] {
        std::fs::write(&path, source).expect("write config");
        let (code, out, err) = run(&["irule", "lint", "--json", location]);
        assert_eq!(code, 2, "{out} {err}");
        let json: serde_json::Value = serde_json::from_str(&out).unwrap();
        let matches: Vec<_> = json["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["ruleId"] == "E208")
            .collect();
        assert_eq!(matches.len(), expected_paths.len(), "{out}");
        for ((row, rule), line) in matches.into_iter().zip(expected_paths).zip(expected_lines) {
            assert_eq!(row["fullPath"], rule);
            assert_eq!(row["line"], line);
            assert_eq!(row["endLine"], line);
            assert_eq!(
                row["endColumn"].as_u64(),
                row["column"].as_u64().map(|column| column + 1)
            );
            assert!(
                row["source"]
                    .as_str()
                    .unwrap()
                    .ends_with(path.file_name().unwrap().to_str().unwrap())
            );
        }
    }
    let (code, out, err) = run(&["irule", "lint", "--format", "sarif", location]);
    let _ = std::fs::remove_file(&path);
    assert_eq!(code, 2, "{out} {err}");
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(json["version"], "2.1.0");
    let results = json["runs"][0]["results"].as_array().unwrap();
    assert!(
        results.iter().any(|row| {
            row["ruleId"] == "E208"
                && row["locations"][0]["physicalLocation"]["region"]["startLine"] == 9
        }),
        "{out}"
    );
}

#[test]
fn context_no_irules_found_exits_1() {
    // A `--rule` filter matching nothing yields no bundles → exit 1.
    let (code, _out, stderr) = run(&[
        "irule",
        "context",
        &fixture("bigip.conf"),
        "--rule",
        "/Common/does-not-exist",
    ]);
    assert_eq!(code, 1);
    assert_eq!(stderr, "error: no iRules found in input\n");
}

#[test]
fn trace_keeps_data_group_from_braced_expression_command() {
    let source = "when HTTP_REQUEST { if {[class match [HTTP::host] equals braced_dg]} { pool selected_pool } }";
    let (code, output, stderr) = run(&[
        "irule",
        "trace",
        "HTTP_REQUEST",
        "--source",
        source,
        "--json",
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        output.contains("\"name\": \"braced_dg\""),
        "the trace must retain the braced-expression data-group: {output}",
    );
}

#[test]
fn trace_uses_the_event_closure_not_the_first_handler_body() {
    let source = concat!(
        "proc helper {} { pool helper_pool }\n",
        "proc dormant {} { pool dormant_pool }\n",
        "when HTTP_REQUEST { pool first_pool; call helper; dormant }\n",
        "when HTTP_REQUEST { pool second_pool }\n",
        "when CLIENT_DATA { pool other_event_pool; call dormant }\n",
    );
    let (code, output, stderr) = run(&[
        "irule",
        "trace",
        "HTTP_REQUEST",
        "--source",
        source,
        "--json",
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    for pool in ["helper_pool", "first_pool", "second_pool"] {
        assert!(
            output.contains(&format!("\"name\": \"{pool}\"")),
            "{output}"
        );
    }
    for dormant in ["dormant_pool", "other_event_pool"] {
        assert!(
            !output.contains(&format!("\"name\": \"{dormant}\"")),
            "{output}"
        );
    }
    assert!(
        output.contains("\"commandCount\": 4"),
        "two handler pools, call, and reached helper pool: {output}"
    );
}

// `--help` must work for every sub, all of which are fully implemented.

#[test]
fn help_works_for_all_subs() {
    for sub in [
        "event-order",
        "event-info",
        "lint",
        "trace",
        "extract",
        "format",
        "minify",
        "context",
    ] {
        let (code, out, _) = run(&["irule", sub, "--help"]);
        assert_eq!(code, 0, "irule {sub} --help should exit 0");
        assert!(!out.is_empty(), "irule {sub} --help should print usage");
    }
}

/// `pgo` is absent from the command surface: clap rejects it as an unknown
/// subcommand (exit 2, "unrecognized subcommand"), rather than being
/// advertised in `--help` as a stub that always exits 2.
#[test]
fn pgo_is_not_a_known_subcommand() {
    let (code, _out, stderr) = run(&["irule", "pgo", "--help"]);
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(
        stderr.contains("unrecognized subcommand") && stderr.contains("pgo"),
        "stderr: {stderr}"
    );
    assert!(
        !stderr.contains("not yet implemented"),
        "must not resurrect the old deferred-verb error text: {stderr}"
    );
}

/// The `irule --help` command listing itself must not advertise `pgo`.
#[test]
fn pgo_not_listed_in_irule_help() {
    let (code, out, _) = run(&["irule", "--help"]);
    assert_eq!(code, 0);
    assert!(
        !out.lines().any(|l| l.trim_start().starts_with("pgo")),
        "irule --help must not list pgo: {out}"
    );
}

// Native-stack safety — `irule minify` calls straight into
// `tcl_lsp_core::minify`, which recurses into `tcl_compiler::analyser`
// (`Analyser::analyse`), on caller-supplied `.irule` file content. Without a
// stack-size guard in `f5_cli::run` (matching `tcl-lsp-server`/`tcl-mcp`/the
// `tcl` CLI), deeply nested iRule input would crash the process with an
// uncatchable SIGABRT.

/// `irule minify --aggressive` on a deeply nested iRule (well past the
/// analyser's `MAX_BODY_DEPTH` of 256) must exit cleanly — with a real
/// result or a reported error — not crash the process.
#[test]
fn minify_aggressive_survives_deeply_nested_irule() {
    const DEPTH: usize = 500;
    let mut source = String::from("when HTTP_REQUEST {\n");
    for _ in 0..DEPTH {
        source.push_str("if {1} {\n");
    }
    source.push_str("pool /Common/p\n");
    for _ in 0..DEPTH {
        source.push_str("}\n");
    }
    source.push_str("}\n");

    let path = std::env::temp_dir().join(format!(
        "f5-irule-issue996-deepnest-{}.irule",
        std::process::id()
    ));
    std::fs::write(&path, &source).expect("write deeply nested fixture");

    let (code, out, err) = run(&["irule", "minify", "--aggressive", path.to_str().unwrap()]);
    let _ = std::fs::remove_file(&path);

    assert!(
        code == 0 || code == 2,
        "expected a clean exit (0 or a reported error, 2), got {code}; stdout={out:?} stderr={err:?}"
    );
}
