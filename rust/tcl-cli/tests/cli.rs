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

//! Structural / literal-assertion tests for the native `tcl` CLI.
//!
//! Each test runs the built `tcl` binary and asserts its output against
//! expectations written directly in this file — exit codes, output
//! substrings, or structural checks on parsed JSON — rather than against
//! committed golden/snapshot fixtures.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn spec_pack_project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/spec-packs/tiny-project")
}

/// An `XDG_CONFIG_HOME` for one spawn that names no directory — unique to
/// the spawn and never created — so no `tcl-lsp/config.ini` can be found
/// under it and nothing is left behind: the global layer every
/// policy-reading verb resolves (`diag`, `lint`, `validate`, `opt`) is empty,
/// and a developer's own `config.ini` cannot fail a test CI passes. A missing
/// file is an absent layer, read silently.
fn absent_config_home() -> PathBuf {
    static SPAWNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let spawn = SPAWNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "tcl-cli-tests-no-config-{}-{spawn}",
        std::process::id()
    ))
}

/// The built `tcl` binary, isolated from the machine's global configuration
/// (`XDG_CONFIG_HOME` is consulted first on every platform). Every spawn in
/// this file starts here; a test that wants a global layer of its own sets
/// `XDG_CONFIG_HOME` again, which overrides this one.
fn tcl() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tcl"));
    command.env("XDG_CONFIG_HOME", absent_config_home());
    command
}

/// Run the built `tcl` binary with `args`, returning captured stdout bytes.
fn run_tcl(args: &[&str]) -> Vec<u8> {
    let output = tcl()
        .args(args)
        .output()
        .expect("failed to spawn tcl binary");
    assert!(
        output.status.success(),
        "tcl {args:?} exited {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn run_tcl_in(current_dir: &std::path::Path, args: &[&str]) -> Output {
    tcl()
        .current_dir(current_dir)
        .args(args)
        .output()
        .expect("failed to spawn tcl binary")
}

#[test]
fn licences_prints_the_third_party_notices() {
    let expected = include_bytes!("../../../THIRD-PARTY-NOTICES.txt");
    assert_eq!(run_tcl(&["licences"]), expected);
    assert_eq!(run_tcl(&["licenses"]), expected);
}

#[test]
fn licences_ends_quietly_when_its_reader_has_enough() {
    let mut child = tcl()
        .arg("licences")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn format_takes_every_option_and_a_comment_outranks_it() {
    let source = "proc p {} {\nfconfigure stdout -blocking yes\n}\n";
    let run = |source: &str, options: &[&str]| {
        let args = [&["format", "--no-colour", "--source", source], options].concat();
        String::from_utf8(run_tcl(&args)).expect("utf-8")
    };
    assert_eq!(
        run(
            source,
            &[
                "--option",
                "indentSize=2",
                "--option",
                "boolean_form=on/off"
            ]
        ),
        "proc p {} {\n  fconfigure stdout -blocking on\n}\n"
    );
    assert_eq!(
        run(
            &format!("# tcl-lsp: format indentSize=3\n{source}"),
            &["--option", "indentSize=2"]
        ),
        "# tcl-lsp: format indentSize=3\nproc p {} {\n   fconfigure stdout -blocking true\n}\n"
    );
    let refused = tcl()
        .args(["format", "--source", source, "--option", "indentSize=0"])
        .output()
        .expect("failed to spawn tcl binary");
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("a number from 1 to 16"));
}

#[test]
fn a_formatting_comment_counts_for_its_own_document() {
    let first = "# tcl-lsp: format indentSize=2\nproc p {} {\nputs 1\n}\n";
    let second = "proc q {} {\nputs 2\n}\n";
    let third = "# tcl-lsp: format indentSize=3\nproc r {} {\nputs 3\n}\n";
    let out = run_tcl(&[
        "format",
        "--no-colour",
        "--source",
        first,
        "--source",
        second,
        "--source",
        third,
    ]);
    let out = String::from_utf8(out).expect("utf-8");
    assert!(out.contains("\n  puts 1\n"), "{out}");
    assert!(out.contains("\n    puts 2\n"), "{out}");
    assert!(out.contains("\n   puts 3\n"), "{out}");
}

#[test]
fn format_keeps_welded_quoted_words_unchanged_3835() {
    let source = r#"set path "a"b"
set path "$a"b
set path "/tmp/$a"/data.txt""
set path {*}"a"b"
set path "a b"
set path "$a"
"#;
    assert_eq!(run_tcl(&["format", "--source", source]), source.as_bytes());
    let out = run_tcl(&[
        "format",
        "--option=enforceBracedVariables=true",
        "--source",
        "set path \"$a\"b\nset path \"$a\"\n",
    ]);
    assert_eq!(out, "set path \"$a\"b\nset path \"${a}\"\n".as_bytes());
}

#[test]
fn command_info_discovers_the_current_projects_spec_pack() {
    let project = spec_pack_project();
    let with_pack = tcl()
        .current_dir(&project)
        .args(["command-info", "::tcl_lsp_fixture::collect", "--json"])
        .output()
        .expect("failed to spawn tcl binary");
    assert!(
        with_pack.status.success(),
        "project pack was not discovered: {}",
        String::from_utf8_lossy(&with_pack.stderr)
    );
    let found: serde_json::Value =
        serde_json::from_slice(&with_pack.stdout).expect("command-info JSON");
    assert_eq!(found["found"], true);
    assert_eq!(
        found["summary"],
        "Evaluate a script while collecting a result in a caller variable."
    );

    let without_pack = tcl()
        .current_dir(project.join("lib"))
        .args(["command-info", "::tcl_lsp_fixture::collect", "--json"])
        .output()
        .expect("failed to spawn tcl binary");
    assert_eq!(without_pack.status.code(), Some(1));
    let missing: serde_json::Value =
        serde_json::from_slice(&without_pack.stdout).expect("command-info JSON");
    assert_eq!(missing["found"], false);
}

/// Regression for #2270: a workspace pack's `command lindex -override` with
/// no `dialects` row answers for `lindex` under a profile, in `command-info`
/// and in `tcl diag`, as the same override scoped to the release does. An
/// override scoped to another release and a pack command without `-override`
/// leave the shipped `lindex` in place.
#[test]
fn an_unscoped_pack_override_answers_under_a_profile() {
    for (name, override_word, scope, dialect, overrides) in [
        ("unscoped", "-override", "", "tcl8.6", true),
        ("scoped", "-override", "dialects tcl8.6", "tcl8.6", true),
        (
            "other-release",
            "-override",
            "dialects tcl8.6",
            "tcl9.0",
            false,
        ),
        ("polite", "", "", "tcl8.6", false),
    ] {
        let project = Scratch::new(&format!("pack-override-{name}"));
        project.write(
            ".tcl-lsp/override.tclspec",
            &format!(
                "speclib probe 2.2 {{\ncommand lindex {override_word} {{\n{scope}\n\
                 arity 7\nhover {{summary {{AUDIT_OVERRIDE}}}}\n}}\n}}\n"
            ),
        );
        project.write("call.tcl", "puts [lindex {a b c} 1]\n");
        let info = run_tcl_in(
            &project.0,
            &["command-info", "lindex", "--dialect", dialect, "--json"],
        );
        assert!(info.status.success(), "{name}: {info:?}");
        let info = String::from_utf8(info.stdout).expect("utf-8 output");
        assert_eq!(info.contains("AUDIT_OVERRIDE"), overrides, "{name}: {info}");
        let diag = run_tcl_in(
            &project.0,
            &["diag", "--json", "--dialect", dialect, "call.tcl"],
        );
        let codes: Vec<String> = diag_positioned_rows(&diag.stdout)
            .into_iter()
            .map(|(_, code, _, _)| code)
            .collect();
        let expected: &[&str] = if overrides { &["E002"] } else { &[] };
        assert_eq!(
            codes, expected,
            "{name}: the override's arity 7 decides the call"
        );
    }
}

#[test]
fn diag_analysis_changes_when_the_current_projects_spec_pack_is_present() {
    let project = spec_pack_project();
    let args = [
        "diag",
        "--source",
        "::tcl_lsp_fixture::collect output",
        "--json",
    ];

    let with_pack = tcl()
        .current_dir(&project)
        .args(args)
        .output()
        .expect("failed to spawn tcl binary");
    assert_eq!(with_pack.status.code(), Some(1));
    let analysed: serde_json::Value =
        serde_json::from_slice(&with_pack.stdout).expect("diag JSON with pack");
    let codes: Vec<&str> = analysed[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter_map(|diagnostic| diagnostic["code"].as_str())
        .collect();
    assert_eq!(codes, ["E002", "W120"]);

    let without_pack = tcl()
        .current_dir(project.join("lib"))
        .args(args)
        .output()
        .expect("failed to spawn tcl binary");
    assert!(without_pack.status.success());
    let opaque: serde_json::Value =
        serde_json::from_slice(&without_pack.stdout).expect("diag JSON without pack");
    assert_eq!(opaque[0]["diagnostics"], serde_json::json!([]));
}

#[test]
fn analyser_only_verbs_install_the_current_projects_spec_pack_overlay() {
    let project = spec_pack_project();
    let source = "::tcl_lsp_fixture::collect output { proc nested {} { expr $input + 1 } }";

    let symbols = run_tcl_in(&project, &["symbols", "--source", source, "--json"]);
    assert!(symbols.status.success());
    let symbols: serde_json::Value =
        serde_json::from_slice(&symbols.stdout).expect("symbols JSON with pack");
    assert!(
        symbols["symbols"]
            .as_array()
            .expect("symbols array")
            .iter()
            .any(|symbol| symbol["name"] == "nested"),
        "the Body role must expose the nested procedure"
    );

    let legacy = run_tcl_in(&project, &["find-legacy", "--source", source, "--json"]);
    assert!(legacy.status.success());
    let legacy: serde_json::Value =
        serde_json::from_slice(&legacy.stdout).expect("find-legacy JSON with pack");
    assert_eq!(legacy["issues"][0]["code"], "W100");

    let minimized = run_tcl_in(
        &project,
        &["minimize", "--source", source, "W100", "--json"],
    );
    assert!(minimized.status.success());
    let minimized: serde_json::Value =
        serde_json::from_slice(&minimized.stdout).expect("minimize JSON with pack");
    assert_eq!(minimized[0]["reproduces"], true);

    let without_pack = run_tcl_in(
        &project.join("lib"),
        &["symbols", "--source", source, "--json"],
    );
    assert!(without_pack.status.success());
    let without_pack: serde_json::Value =
        serde_json::from_slice(&without_pack.stdout).expect("symbols JSON without pack");
    assert_eq!(without_pack["count"], 0);
}

#[test]
fn explore_uses_the_current_projects_active_spec_pack_registry() {
    let project = spec_pack_project();
    let source = "::tcl_lsp_fixture::collect output { set value 1 }";
    let args = ["explore", "--source", source, "--json"];

    let with_pack = run_tcl_in(&project, &args);
    assert!(with_pack.status.success());
    let with_pack: serde_json::Value =
        serde_json::from_slice(&with_pack.stdout).expect("explore JSON with pack");
    assert_eq!(
        with_pack["semantic"][0]["invocations"][0]["resolution"],
        "resolved"
    );
    assert_eq!(
        with_pack["worldSsa"][0]["invocations"][0]["command"],
        "::tcl_lsp_fixture::collect"
    );

    let without_pack = run_tcl_in(&project.join("lib"), &args);
    assert!(without_pack.status.success());
    let without_pack: serde_json::Value =
        serde_json::from_slice(&without_pack.stdout).expect("explore JSON without pack");
    assert_eq!(
        without_pack["semantic"][0]["invocations"][0]["resolution"],
        "unresolved-unknown-literal-head"
    );
}

#[test]
fn cli_publishes_project_pack_hooks() {
    let project = spec_pack_project();
    // The pack declares its commands from 8.6; with no release named the fold
    // would have to hold on 8.4 and 8.5 too (#2373).
    let args = [
        "opt",
        "--dialect",
        "tcl8.6",
        "--source",
        "set length [::tcl_lsp_fixture::strlen abcde]",
    ];

    let with_pack = run_tcl_in(&project, &args);
    assert!(with_pack.status.success());
    let with_pack = String::from_utf8(with_pack.stdout).expect("UTF-8 opt output");
    assert!(
        with_pack.contains("set length 5"),
        "hook did not fold: {with_pack}"
    );
    assert!(
        with_pack.contains("O129"),
        "hook rewrite was not reported: {with_pack}"
    );

    let without_pack = run_tcl_in(&project.join("lib"), &args);
    assert!(without_pack.status.success());
    let without_pack = String::from_utf8(without_pack.stdout).expect("UTF-8 opt output");
    assert!(without_pack.contains("::tcl_lsp_fixture::strlen abcde"));
    assert!(!without_pack.contains("O129"));
}

#[test]
fn highlight_uses_the_current_projects_spec_pack_registry() {
    let project = spec_pack_project();
    let args = [
        "highlight",
        "--source",
        "::tcl_lsp_fixture::catalog names",
        "--format",
        "html",
    ];

    let with_pack = run_tcl_in(&project, &args);
    assert!(with_pack.status.success());
    let with_pack = String::from_utf8(with_pack.stdout).expect("UTF-8 highlight output");
    assert!(
        with_pack.contains("color:#2c5282;\">names</span>"),
        "pack subcommand was not highlighted: {with_pack}"
    );

    let without_pack = run_tcl_in(&project.join("lib"), &args);
    assert!(without_pack.status.success());
    let without_pack = String::from_utf8(without_pack.stdout).expect("UTF-8 highlight output");
    assert!(!without_pack.contains("color:#2c5282;\">names</span>"));
}

#[test]
fn explore_json_emits_the_contract_keys() {
    let out = run_tcl(&["explore", "--source", "set x 1\nputs $x", "--json"]);
    let value: serde_json::Value =
        serde_json::from_slice(&out).expect("explore --json must emit valid JSON");
    let obj = value.as_object().expect("top-level object");
    // A representative spread of views is present.
    for key in [
        "meta",
        "ir",
        "cfgPreSsa",
        "cfgPostSsa",
        "segments",
        "asm",
        "stats",
    ] {
        assert!(obj.contains_key(key), "missing explorer key {key:?}");
    }
}

#[test]
fn explore_irules_flow_reports_getter_and_repeated_decode_sites() {
    let source = "proc audit {} { set saved [HTTP::uri]; log local0. $saved; return }\n\
when HTTP_REQUEST {\n    log local0. [HTTP::query]\n    set uri [HTTP::uri]\n    set snapshot $uri\n    set first [URI::decode $uri]\n    set unrelated green\n    set second [URI::decode $uri]\n    set third [URI::decode $snapshot]\n}\n";
    let out = run_tcl(&[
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
    let getter: Vec<_> = flow.iter().filter(|w| w["code"] == "IRULE3102").collect();
    assert_eq!(getter.len(), 1, "{flow:?}");
    assert_eq!(getter[0]["severity"], "warning");
    assert_eq!(getter[0]["range"]["startLine"], 3);
    assert_eq!(getter[0]["range"]["startCol"], 13);
    assert_eq!(getter[0]["range"]["endCol"], 22);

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
fn diag_routes_bigip_configuration_in_mixed_inputs() {
    let workspace = Scratch::new("bigip-diag");
    let config = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/routing {
    when HTTP_REQUEST {
        set saved [HTTP::path -normalized]
        set note {😀}; if {[URI::query ${saved} mode] eq {}} {return}
        pool /Common/no_such_pool
    }
}
";
    workspace.write("bigip.conf", config);
    workspace.write("legacy.SCF", &config.replace("21.1.0.1", "12.0.0"));
    workspace.write("a.tcl", "workspace_helper\nmissing_in_workspace\n");
    workspace.write("z.tcl", "proc workspace_helper {} {}\n");
    let output = run_tcl(&[
        "diag",
        "--format",
        "sarif",
        "--fail-on",
        "none",
        workspace.0.to_str().unwrap(),
    ]);
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let results = report["runs"][0]["results"].as_array().unwrap();
    let artifact = |row: &serde_json::Value| {
        row["locations"][0]["physicalLocation"]["artifactLocation"]["uri"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let queries: Vec<_> = results
        .iter()
        .filter(|row| row["ruleId"] == "IRULE3103")
        .collect();
    assert_eq!(queries.len(), 1, "{report}");
    assert!(artifact(queries[0]).ends_with("bigip.conf"), "{report}");
    let line = config.lines().nth(4).unwrap();
    let offset = line.find("${saved}").unwrap();
    let column = line[..offset].encode_utf16().count() + 1;
    let region = &queries[0]["locations"][0]["physicalLocation"]["region"];
    assert_eq!(region["startLine"], 5);
    assert_eq!(region["startColumn"], column);
    assert_eq!(region["endColumn"], column + "${saved}".len());

    for file in ["bigip.conf", "legacy.SCF"] {
        assert!(
            results
                .iter()
                .any(|row| row["ruleId"] == "BIGIP6002" && artifact(row).ends_with(file)),
            "{report}"
        );
    }
    let unknown: Vec<_> = results
        .iter()
        .filter(|row| row["ruleId"] == "W123")
        .collect();
    assert_eq!(unknown.len(), 1, "{report}");
    assert!(artifact(unknown[0]).ends_with("a.tcl"), "{report}");
    assert!(
        unknown[0]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("missing_in_workspace")
    );
}

#[test]
fn diag_scopes_source_suppressions_to_each_embedded_irule() {
    let workspace = Scratch::new("bigip-diag-suppressions");
    let config = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/hidden {
    # tcl-lsp: disable=IRULE3103,BIGIP6002
    when HTTP_REQUEST {
        set hidden [URI::query [HTTP::path] mode]
        pool /Common/no_such_pool
    }
}
ltm rule /Common/partial {
    when HTTP_REQUEST {
        # noqa: IRULE3103
        set hidden [URI::query [HTTP::path] mode]
        set shown [URI::query [HTTP::path] mode]
    }
}
";
    let path = workspace.write("custom.conf", config);
    let args = [
        "diag",
        "--dialect",
        "f5-bigip",
        "--json",
        "--show-suppressed",
        "--fail-on",
        "none",
        path.to_str().unwrap(),
    ];
    let output = run_tcl(&args);
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let shown = report[0]["diagnostics"].as_array().unwrap();
    let queries: Vec<_> = shown
        .iter()
        .filter(|row| row["code"] == "IRULE3103")
        .collect();
    assert_eq!(queries.len(), 1, "{report}");
    assert_eq!(queries[0]["line"], 13);
    assert!(
        shown.iter().any(|row| row["code"] == "BIGIP6002"),
        "{report}"
    );
    let hidden = diag_suppressed_rows(&output);
    for (line, reason) in [(5, "file-directive"), (12, "inline-directive")] {
        assert!(
            hidden.iter().any(|row| row["code"] == "IRULE3103"
                && row["line"] == line
                && row["reason"] == reason),
            "{report}"
        );
    }

    let unsuppressed = [&args[..], &["--ignore-source-suppressions"]].concat();
    let output = run_tcl(&unsuppressed);
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(
        report[0]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["code"] == "IRULE3103")
            .count(),
        3,
        "{report}"
    );
}

/// The SCCP view and the interprocedural view spell one constant the same
/// way, as the fold spells it (issue #2405).
#[test]
fn explore_sccp_and_interprocedural_spell_a_constant_alike() {
    let source = "proc p {} {set x [expr {1e300 * 10.0}]; return $x}\nputs [p]";
    let out = run_tcl(&[
        "explore",
        "--source",
        source,
        "--json",
        "--show",
        "sccp,interprocedural",
    ]);
    let value: serde_json::Value = serde_json::from_slice(&out).expect("explore JSON");
    let p_sccp = value["sccp"]
        .as_array()
        .and_then(|units| units.iter().find(|u| u["name"] == "::p"))
        .expect("::p in the SCCP view");
    let lattice = p_sccp["values"][0]["lattice"].as_str().expect("lattice");
    let shape = value["interprocedural"][0]["returnShape"]
        .as_str()
        .expect("returnShape");
    assert_eq!(lattice, "const(1e+301)");
    assert_eq!(lattice, shape);
}

#[test]
fn explore_summary_lists_views() {
    let out = run_tcl(&["explore", "--source", "set x 1"]);
    let text = String::from_utf8(out).expect("utf-8 summary");
    assert!(text.contains("Compiler explorer summary"));
    assert!(text.contains("ir:"));
}

/// Smoke variant of [`explore_summary_lists_views`]: the cheapest possible
/// "the `tcl` binary still starts, parses its args, and reports success" CLI
/// invocation, on the default-features surface only (no `--tui`).
#[test]
fn smoke_explore_reports_summary_for_tiny_snippet() {
    let out = run_tcl(&["explore", "--source", "set x 1"]);
    let text = String::from_utf8(out).expect("utf-8 summary");
    assert!(text.contains("Compiler explorer summary"));
}

#[test]
fn explore_text_renders_box_drawing_trees() {
    let out = run_tcl(&[
        "explore",
        "--source",
        "set x 1\nputs $x",
        "--text",
        "--show",
        "ir",
        "--no-colour",
    ]);
    let text = String::from_utf8(out).expect("utf-8 text render");
    assert!(text.contains("=== ir ==="), "section header present");
    assert!(
        text.contains("├── ") || text.contains("└── "),
        "box-drawing tree connectors present"
    );
    assert!(!text.contains('\x1b'), "no ANSI escapes with --no-colour");
}

// When CODE fires on no input, the verb prints `CODE does not fire on any
// input.` to stderr and exits 1.
#[test]
fn minimize_missing_code_errors() {
    let input = fixtures_dir().join("minimize.tcl");
    let output = tcl()
        .args(["minimize", input.to_str().unwrap(), "ZZZ999"])
        .output()
        .expect("failed to spawn tcl binary");
    assert_eq!(output.status.code(), Some(1), "exit code");
    assert!(output.stdout.is_empty(), "no stdout on the no-fire path");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "ZZZ999 does not fire on any input.\n",
    );
}

// Property test (the task's explicit requirement): the reduced reproducer must
// still fire CODE. We assert it two ways — the verb's own `reproduces` flag in
// the JSON, and independently by re-running `tcl diag` on the reduced source
// and confirming CODE is present. This is the invariant that makes a minimised
// snippet a valid bug-report repro regardless of how far ddmin reduced.
#[test]
fn minimize_reduced_output_still_fires() {
    let input = fixtures_dir().join("minimize.tcl");
    let out = run_tcl(&["minimize", input.to_str().unwrap(), "W100", "--json"]);
    let value: serde_json::Value =
        serde_json::from_slice(&out).expect("minimize --json must emit valid JSON");
    let items = value.as_array().expect("top-level array");
    assert!(!items.is_empty(), "W100 fires, so there is a result");
    for item in items {
        assert_eq!(
            item["reproduces"],
            serde_json::Value::Bool(true),
            "the verb reports the reduction reproduces"
        );
        let reduced = item["source"].as_str().expect("source string");
        // Independently confirm the analyser still fires W100 on the reduced
        // snippet via `tcl diag --json`. `diag` exits 1 when it finds a
        // problem-severity diagnostic (W100 is an error), so we read its stdout
        // directly rather than through the success-asserting `run_tcl`.
        let diag = tcl()
            .args(["diag", "--source", reduced, "--json"])
            .output()
            .expect("failed to spawn tcl binary")
            .stdout;
        let report: serde_json::Value =
            serde_json::from_slice(&diag).expect("diag --json must emit valid JSON");
        let fires = report
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["diagnostics"].as_array())
            .flatten()
            .any(|d| d["code"] == serde_json::Value::String("W100".to_owned()));
        assert!(fires, "reduced source {reduced:?} must still fire W100");
    }
}

#[test]
fn minify_symbol_map_written_for_plain_minify() {
    // `tcl minify --symbol-map FILE` without `--compact`/`--aggressive` must
    // still create the map file (an empty / identity map), not silently skip
    // it — otherwise a later `unminify-error` fails on a missing path
    // (issue 198).
    let input = fixtures_dir().join("greet.tcl");
    let scratch = Scratch::new("symmap");
    let map = scratch.0.join("symmap.txt");
    let _ = run_tcl(&[
        "minify",
        "--symbol-map",
        map.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(
        map.exists(),
        "plain minify must still write the requested --symbol-map file"
    );
}

#[test]
fn aggressive_minify_preserves_braced_unicode_expression_variable() {
    use tcl_dialect::TclVersion;
    use tcl_test_support::{run_script, witness_tclsh};

    let source = "set {متغير} yes\nputs [expr {${متغير} eq \"yes\"}]\n";
    for version in [TclVersion::V8_4, TclVersion::V8_6, TclVersion::V9_0] {
        let dialect = format!("tcl{}", version.version_string());
        let minified = run_tcl(&[
            "minify",
            "--aggressive",
            "--dialect",
            &dialect,
            "--source",
            source,
        ]);
        if let Some(tclsh) = witness_tclsh(version) {
            let original = run_script(&tclsh.path, source.as_bytes()).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            assert_eq!(original.stdout, b"1\n", "{dialect}");
            let rewritten = run_script(&tclsh.path, &minified).expect("run minified");
            assert_eq!(rewritten, original, "{dialect}");
        }
    }
}

#[test]
fn aggressive_minify_keeps_words_tcl_reads_in_full_3324() {
    use tcl_dialect::TclVersion;
    use tcl_test_support::{run_script, witness_tclsh};

    let source = "proc p {} {return -code error oops}\nunset -nocomplain x\n\
                  puts -nonewline [catch p m]:$m\n\
                  puts {hello-world hello-world hello-world hello-world hello-world}\n";
    for version in [TclVersion::V8_4, TclVersion::V8_6, TclVersion::V9_1] {
        let dialect = format!("tcl{}", version.version_string());
        let args = [
            "minify",
            "--aggressive",
            "--dialect",
            &dialect,
            "--source",
            source,
        ];
        let minified = String::from_utf8(run_tcl(&args)).expect("utf-8 output");
        assert!(minified.contains("return -code 1 oops"), "{minified}");
        assert!(minified.contains("unset -nocomplain x"), "{minified}");
        assert!(minified.contains("puts -nonewline "), "{minified}");
        if let Some(tclsh) = witness_tclsh(version) {
            let original = run_script(&tclsh.path, source.as_bytes()).expect("run original");
            let rewritten = run_script(&tclsh.path, minified.as_bytes()).expect("run minified");
            assert_eq!(rewritten, original, "{dialect}: {minified}");
        }
    }
}

#[test]
fn compact_minify_keeps_tcl84_low_byte_variable_reads_2667() {
    use tcl_dialect::TclVersion;
    use tcl_test_support::{run_script_utf8, witness_tclsh};

    // Tcl 8.4 reads `$م` as a variable before `تغير`, in words, quoted
    // strings and expressions; later releases read the `$` as text.
    let sources = [
        "proc p {} {set متغير local; set م prefix; puts $متغير}; p\n",
        "proc p {} {set م prefix; puts \"$متغير\"}; p\n",
        "proc p {} {set م 2; puts [catch {expr {$م*3}} r]/$r}; p\n",
    ];
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let dialect = format!("tcl{}", version.version_string());
        let Some(tclsh) = witness_tclsh(version) else {
            continue;
        };
        for source in sources {
            let minified = run_tcl(&[
                "minify",
                "--compact",
                "--dialect",
                &dialect,
                "--source",
                source,
            ]);
            let original = run_script_utf8(&tclsh.path, source.as_bytes()).expect("run original");
            let rewritten = run_script_utf8(&tclsh.path, &minified).expect("run minified");
            assert_eq!(
                rewritten,
                original,
                "{dialect}: {}",
                String::from_utf8_lossy(&minified)
            );
        }
    }
}

/// `tcl diag` over several inputs is a multi-file compilation, so a call in
/// one file must be visible to another file's interprocedural constant seed.
/// The library's two callers agree, but on its own it cannot claim they are
/// all its callers: a script that sources it can call the helper with anything
/// (#2134). Named beside a file that calls it with `prod` too, the fold on
/// `$mode eq "prod"` is expected (I230); beside one that passes `dev`, not.
#[test]
fn diag_shares_call_sites_across_inputs() {
    let lib = fixtures_dir().join("issue977Lib.tcl");
    let main = fixtures_dir().join("issue977Main.tcl");
    let diag = |inputs: &[&std::path::Path]| {
        let mut args = vec!["diag"];
        args.extend(inputs.iter().map(|p| p.to_str().expect("utf-8 path")));
        String::from_utf8(run_tcl_allow_failure(&args)).expect("utf-8 output")
    };
    let alone = diag(&[&lib]);
    assert!(
        !alone.contains("I230"),
        "a file on its own does not hold every caller of its procedures: {alone}"
    );
    let scratch = Scratch::new("issue977-agreeing");
    let agreeing = scratch.write(
        "agreeing.tcl",
        "source issue977Lib.tcl\nissue977_helper prod\n",
    );
    let agreed = diag(&[&lib, &agreeing]);
    assert!(
        agreed.contains("I230"),
        "every caller the two inputs hold passes \"prod\": {agreed}"
    );
    let together = diag(&[&lib, &main]);
    assert!(
        !together.contains("I230"),
        "issue977Main.tcl calls the helper with \"dev\": {together}"
    );
}

/// `(file name, code, line, column)` of every row in a `diag --json` report,
/// sorted — the file name only, so the scratch directory drops out.
fn diag_positioned_rows(out: &[u8]) -> Vec<(String, String, u64, u64)> {
    let report: serde_json::Value = serde_json::from_slice(out).expect("diag JSON");
    let mut rows: Vec<(String, String, u64, u64)> = report
        .as_array()
        .expect("report array")
        .iter()
        .flat_map(|file| {
            let name = std::path::Path::new(file["file"].as_str().expect("file"))
                .file_name()
                .and_then(|n| n.to_str())
                .expect("file name")
                .to_owned();
            file["diagnostics"]
                .as_array()
                .expect("diagnostics")
                .iter()
                .map(move |d| {
                    (
                        name.clone(),
                        d["code"].as_str().expect("code").to_owned(),
                        d["line"].as_u64().expect("line"),
                        d["column"].as_u64().expect("column"),
                    )
                })
        })
        .collect();
    rows.sort();
    rows
}

/// `tcl diag` over `scratch`'s `inputs` (a file name each), as positioned rows.
fn diag_rows_in(scratch: &Scratch, inputs: &[&str]) -> Vec<(String, String, u64, u64)> {
    diag_rows_in_with(scratch, &[], inputs)
}

fn diag_rows_in_with(
    scratch: &Scratch,
    flags: &[&str],
    inputs: &[&str],
) -> Vec<(String, String, u64, u64)> {
    let mut args: Vec<String> = vec!["diag".to_owned(), "--json".to_owned()];
    args.extend(flags.iter().map(|flag| (*flag).to_owned()));
    args.extend(inputs.iter().map(|name| {
        scratch
            .0
            .join(name)
            .to_str()
            .expect("utf-8 path")
            .to_owned()
    }));
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    diag_positioned_rows(&run_tcl_allow_failure(&borrowed))
}

fn row(file: &str, code: &str, line: u64, column: u64) -> (String, String, u64, u64) {
    (file.to_owned(), code.to_owned(), line, column)
}

/// The procedure a `subst -nocommands` factory call materialises exists once
/// that call has run: tclsh 8.4 to 9.1 print `8080` for `factory.tcl`, so its
/// call is no unknown command (#2143). A call before the factory runs, a
/// command nothing defines, a child `rename` deleted before the call, and a
/// math function of the child's name (resolved in `::tcl::mathfunc`) still
/// fail in tclsh and keep W123.
#[test]
fn diag_knows_the_procedure_a_factory_call_materialises() {
    let scratch = Scratch::new("factory-materialised-proc");
    let factory = "proc Configure {name default d} {\n  proc $name {x} [subst -nocommands {return $default}]\n}\n";
    scratch.write(
        "factory.tcl",
        &format!("{factory}Configure port 8080 {{the port}}\nputs [port ignored]\n"),
    );
    scratch.write(
        "missing.tcl",
        &format!("{factory}puts [port 1]\nConfigure port 8080 {{the port}}\nputs [nosuch 1]\n"),
    );
    let rows = diag_rows_in(&scratch, &["factory.tcl"]);
    assert!(
        !rows.iter().any(|(_, code, _, _)| code == "W123"),
        "{rows:?}"
    );
    assert!(rows.contains(&row("factory.tcl", "W214", 4, 1)), "{rows:?}");
    let unknown: Vec<_> = diag_rows_in(&scratch, &["missing.tcl"])
        .into_iter()
        .filter(|(_, code, _, _)| code == "W123")
        .map(|(_, _, line, column)| (line, column))
        .collect();
    assert_eq!(unknown, [(4, 7), (6, 7)]);
    scratch.write(
        "gone.tcl",
        &format!(
            "{factory}Configure port 8080 {{the port}}\nrename port {{}}\nputs [port ignored]\n\
             Configure host h {{the host}}\nputs [expr {{host(1)}}]\n"
        ),
    );
    let unknown: Vec<_> = diag_rows_in(&scratch, &["gone.tcl"])
        .into_iter()
        .filter(|(_, code, _, _)| code == "W123")
        .map(|(_, _, line, column)| (line, column))
        .collect();
    assert_eq!(unknown, [(6, 7), (8, 13)]);
}

/// A factory with a literal body, one that computes several names, and a
/// second factory call over the same name (#2143). The unknown calls, and only
/// those, raise `invalid command name` in tclsh 8.4 to 9.1.
#[test]
fn diag_knows_the_procedures_any_literal_factory_call_makes() {
    let scratch = Scratch::new("factory-made-procs");
    let make = "proc Make {name} {proc $name {x} {return $x}}\n";
    let cases = [
        (format!("{make}Make port\nputs [port hi]\n"), vec![]),
        (
            "proc Make {name default} {\n  proc $name {} [subst -nocommands {return $default}]\n}\n\
             Make port 1\nputs [port]\nMake port 2\nputs [port]\n"
                .to_owned(),
            vec![],
        ),
        (
            "proc Make {n} {\n  proc get_$n {} {return 1}\n  proc set_$n {v} {return $v}\n}\n\
             Make a\nputs [get_a][set_a 2]\nputs [get_b]\n"
                .to_owned(),
            vec![7],
        ),
        (
            format!("proc user {{}} {{return [port hi]}}\n{make}Make port\nputs [user]\n"),
            vec![],
        ),
        (format!("{make}if 0 {{Make port}}\nputs [port 1]\n"), vec![3]),
        (format!("{make}set l {{port q}}\ncatch {{Make {{*}}$l}}\nputs [port 1]\n"), vec![4]),
        (
            "proc Make {name} {\n  if {$name eq {port}} return\n  proc $name {x} {return $x}\n}\n\
             Make port\nputs [port 1]\n"
                .to_owned(),
            vec![6],
        ),
        (
            format!("{make}proc Make {{name}} {{}}\nMake port\nputs [port 1]\n"),
            vec![4],
        ),
        (
            "proc Make {name} {proc $name {} [return ignored]}\nMake port\nputs [port]\n".to_owned(),
            vec![3],
        ),
        (
            "proc Stop {} {error stop}\nproc Make {name} {proc $name {} [Stop]}\n\
             catch {Make port}\nMake port\nputs [port]\n"
                .to_owned(),
            vec![5],
        ),
        (
            "proc Body {} {return {return hi}}\nproc Make {name} {proc $name {} [Body]}\n\
             Make port\nputs [port]\n"
                .to_owned(),
            vec![],
        ),
        (
            "proc Make {name text} {proc $name {} [list return $text]}\nMake port hi\n\
             puts [port]\n"
                .to_owned(),
            vec![],
        ),
    ];
    for (index, (source, unknown)) in cases.iter().enumerate() {
        let file = format!("made{index}.tcl");
        scratch.write(&file, source);
        let rows: Vec<u64> = diag_rows_in(&scratch, &[&file])
            .into_iter()
            .filter(|(_, code, _, _)| code == "W123")
            .map(|(_, _, line, _)| line)
            .collect();
        assert_eq!(&rows, unknown, "{source}");
    }
}

#[test]
fn diag_resolves_literal_regex_arguments_and_flags() {
    let scratch = Scratch::new("regex-compile-diagnostics");
    scratch.write(
        "patterns.tcl",
        "regexp -expanded {a # ( ignored} sample
regexp -start -expanded {a(} sample
regsub {a[} input replacement
lsearch -regexp {item} {a{256}}
switch -regexp -- item { {prefix(} {puts hit} default {puts miss} }
switch -regexp -- item {prefix[} {puts hit}
switch -glob -- item {prefix[} {puts hit}
proc regexp args {}
regexp {a(} sample
",
    );
    let diagnostics: Vec<_> = diag_rows_in(&scratch, &["patterns.tcl"])
        .into_iter()
        .filter(|(_, code, _, _)| code == "E208")
        .map(|(_, _, line, _)| line)
        .collect();
    assert_eq!(diagnostics, [2, 3, 4, 5, 6]);
}

#[test]
fn diag_regex_cost_follows_the_parsed_pattern() {
    let scratch = Scratch::new("regex-cost-diagnostics");
    scratch.write(
        "cost.tcl",
        "regexp {(a|b)+} sample
regexp {(ab|ac)+} sample
regexp -nocase {(a|A)+} sample
regexp {(a|A)+} sample
regexp -expanded {word # (a+)+} sample
regexp {(?q)(a+)+} sample
regexp {([a+]+)+} sample
lsearch -regexp {sample} {(x|xx)+}
switch -regexp $subject { {(cat|catcat)+} {puts hit} }
set pattern {(a+)+}
regexp $pattern sample
regexp -about {(a+)+}
regexp {(p|qr|pqr)+} sample
regexp {(p|qr|pq)+} sample
",
    );
    let rows: Vec<_> = diag_rows_in(&scratch, &["cost.tcl"])
        .into_iter()
        .filter(|(_, code, _, _)| code == "W303")
        .map(|(_, _, line, column)| (line, column))
        .collect();
    assert_eq!(
        rows.iter().map(|&(line, _)| line).collect::<Vec<_>>(),
        [3, 7, 8, 9, 10, 13],
        "{rows:?}"
    );
    assert_eq!(
        rows[4],
        (10, 16),
        "the repetition starts at the inner quantifier of the reaching literal"
    );
}

#[test]
fn diag_irules_regex_checks_share_parsed_facts() {
    let source = r"when HTTP_REQUEST {
    if {[HTTP::host] matches_regex {(?i)^api\.example.com$}} { return }
    if {[HTTP::uri] matches_regex {^/api/(?:red|blue)}} { return }
    if {[HTTP::uri] matches_regex {^/api/.*[?]key=}} { return }
    if {[HTTP::uri] matches_regex {^key=}} { return }
    regexp {(ab|ac)+} value
    regexp {^/api/} value
    if {[HTTP::host] matches_regex {([a-c]|[b-d])+}} { return }
}";
    let rows = diag_positioned_rows(&run_tcl_allow_failure(&[
        "diag",
        "--json",
        "--dialect",
        "f5-irules",
        "--source",
        source,
    ]));
    let lines = |code: &str| {
        rows.iter()
            .filter(|(_, found, _, _)| found == code)
            .map(|(_, _, line, _)| *line)
            .collect::<Vec<_>>()
    };
    assert_eq!(lines("W316"), [2], "{rows:?}");
    assert_eq!(lines("IRULE3103"), [3, 5], "{rows:?}");
    assert_eq!(lines("W303"), [8], "{rows:?}");
    assert!(lines("IRULE2101").contains(&7), "{rows:?}");
    assert!(!lines("IRULE2101").contains(&6), "{rows:?}");
}

#[test]
fn diag_ipv4_regex_marks_grouped_octet_wildcard_separators() {
    const OCTET: &str = "(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)";
    let mixed = format!(r"^{OCTET}.{OCTET}\.{OCTET}.{OCTET}$");
    let all_literal = format!(r"^{OCTET}[.]{OCTET}\.{OCTET}\x2e{OCTET}$");
    let exact = format!(r"\A{OCTET}.{OCTET}.{OCTET}.{OCTET}\Z");
    let source = format!(
        "set note {{😀}}; regexp {{{mixed}}} sample\n\
         regexp -lineanchor {{{exact}}} sample\n\
         regexp -lineanchor {{{mixed}}} sample\n\
         regexp {{{all_literal}}} sample\n\
         regexp {{{OCTET}.{OCTET}.{OCTET}.{OCTET}$}} sample\n\
         regexp {{^{OCTET}.{OCTET}.{OCTET}$}} sample\n\
         regexp {{^{OCTET}.{OCTET}.{OCTET}.26[0-9]$}} sample\n\
         regexp {{^{OCTET}.{OCTET}.{OCTET}.([0-9]?|25)$}} sample\n\
         regexp {{^{OCTET}.{OCTET}.{OCTET}.(2a|25)$}} sample\n\
         regexp {{^{OCTET}.{OCTET}.{OCTET}.[^0-9]$}} sample\n\
         regexp {{^{OCTET}..{OCTET}.{OCTET}.{OCTET}$}} sample\n\
         regexp {{^{OCTET}.{OCTET}.{OCTET}.{OCTET}:80$}} sample\n\
         regexp {{^{OCTET}.{OCTET}.{OCTET}.(25|2.6)$}} sample\n"
    );
    let expected: Vec<_> = source
        .lines()
        .take(2)
        .enumerate()
        .flat_map(|(line, text)| {
            text.match_indices(").(").map(move |(index, _)| {
                let start = u64::try_from(text[..=index].encode_utf16().count()).unwrap() + 1;
                (u64::try_from(line).unwrap() + 1, start, start + 1)
            })
        })
        .collect();
    assert_eq!(expected.len(), 5);
    assert_eq!(w316_sarif_regions(&source), expected);
}

#[test]
fn diag_ipv4_regex_marks_each_written_separator_once_under_fixed_repetition() {
    const OCTET: &str = "(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)";
    let source = format!(
        r"set note {{😀}}; regexp {{^(?:{OCTET}.){{3}}{OCTET}$}} sample
regexp {{^(?:{OCTET}.){{2}}{OCTET}.{OCTET}$}} sample
regexp {{^(?:2[0-4][0-9]\.){{2}}25[0-5].19[0-9]$}} sample
regexp {{^(?:\d{{1,3}}.){{3}}\d{{1,3}}$}} sample
regexp {{^(?:{OCTET}\.){{3}}{OCTET}$}} sample
regexp {{^(?:{OCTET}.){{2,3}}{OCTET}$}} sample
regexp {{^(?:{OCTET}.){{4}}{OCTET}$}} sample
regexp {{^(?:{OCTET}.){{255}}{OCTET}$}} sample
regexp {{^(?:{OCTET}.?){{3}}{OCTET}$}} sample
regexp {{^(?:\d+.){{3}}\d+$}} sample
regexp {{^(?:{OCTET}.){{3}}26[0-9]$}} sample
regexp {{(?:{OCTET}.){{3}}{OCTET}$}} sample
regexp {{^(?:{OCTET}.){{3}}{OCTET}:80$}} sample
"
    );
    let expected: Vec<_> = source
        .lines()
        .take(4)
        .enumerate()
        .flat_map(|(line, text)| {
            text.match_indices('.').filter_map(move |(index, _)| {
                let prefix = &text[..index];
                let start = u64::try_from(prefix.encode_utf16().count()).unwrap() + 1;
                (!prefix.ends_with('\\')).then_some((
                    u64::try_from(line).unwrap() + 1,
                    start,
                    start + 1,
                ))
            })
        })
        .collect();
    assert_eq!(expected.len(), 5);
    assert_eq!(w316_sarif_regions(&source), expected);
}

fn w316_sarif_regions(source: &str) -> Vec<(u64, u64, u64)> {
    let output = run_tcl_allow_failure(&["diag", "--format", "sarif", "--source", source]);
    let sarif: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let mut findings: Vec<_> = sarif["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|result| result["ruleId"] == "W316")
        .flat_map(|result| result["locations"].as_array().unwrap())
        .map(|location| {
            let region = &location["physicalLocation"]["region"];
            (
                region["startLine"].as_u64().unwrap(),
                region["startColumn"].as_u64().unwrap(),
                region["endColumn"].as_u64().unwrap(),
            )
        })
        .collect();
    findings.sort_unstable();
    findings
}

#[test]
fn diag_regex_replacement_checks_only_resolved_templates() {
    let source = r"regsub -all {(a)} $subject {\2}
regsub {(a)|(b)} $subject {\2}
regsub -command {(a)} $subject {list \2}
regsub $pattern $subject {\2}
regsub {(a)} $subject $template
regsub -- {(a)} $subject {& \0 \1 \& \\2}
regsub {(?q)(a)} $subject {\1}
";
    let rows = diag_positioned_rows(&run_tcl_allow_failure(&[
        "diag",
        "--json",
        "--dialect",
        "tcl9.0",
        "--source",
        source,
    ]));
    let lines: Vec<_> = rows
        .iter()
        .filter(|(_, code, _, _)| code == "W317")
        .map(|(_, _, line, _)| *line)
        .collect();
    assert_eq!(lines, [1, 7], "{rows:?}");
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
    let args = [
        "diag",
        "--json",
        "--dialect",
        "f5-irules",
        "--source",
        source,
    ];
    let normal = diag_positioned_rows(&run_tcl_allow_failure(&args));
    assert!(
        normal
            .iter()
            .any(|(_, code, line, _)| code == "E208" && *line == 2),
        "{normal:?}"
    );
    assert!(
        !normal.iter().any(|(_, code, _, _)| code == "IRULE2102"),
        "{normal:?}"
    );
    let mut enabled = args.to_vec();
    enabled.extend(["--enable", "IRULE2102"]);
    let style: Vec<_> = diag_positioned_rows(&run_tcl_allow_failure(&enabled))
        .into_iter()
        .filter(|(_, code, _, _)| code == "IRULE2102")
        .map(|(_, _, line, _)| line)
        .collect();
    assert_eq!(style, [3, 5]);
}

#[test]
fn diag_irule_source_size_marks_the_first_excess_character() {
    let scratch = Scratch::new("irule-source-size");
    let body = format!("# {}\n", "a".repeat(65_517));
    let unicode_body = format!("# {}😀\n", "a".repeat(65_513));
    scratch.write("fits.irule", &body);
    scratch.write("exceeds.irule", &(body + "# extra\n"));
    scratch.write("unicode-fits.irule", &unicode_body);
    scratch.write("unicode-exceeds.irule", &(unicode_body + "# extra\n"));
    scratch.write("crosses.irule", &format!("# {}😀\n", "a".repeat(65_517)));
    let files = [
        "fits.irule",
        "exceeds.irule",
        "unicode-fits.irule",
        "unicode-exceeds.irule",
        "crosses.irule",
    ];
    let diagnostics: Vec<_> = diag_rows_in(&scratch, &files)
        .into_iter()
        .filter(|(_, code, _, _)| code == "IRULE2201")
        .collect();
    assert_eq!(
        diagnostics,
        [
            row("crosses.irule", "IRULE2201", 1, 65_520),
            row("exceeds.irule", "IRULE2201", 2, 1),
            row("unicode-exceeds.irule", "IRULE2201", 2, 1),
        ]
    );
}

#[test]
fn diag_failure_threshold_keeps_printing_findings() {
    let source = "puts $missing";
    let args = ["diag", "--json", "--source", source];
    let default = tcl().args(args).output().unwrap();
    let errors_only = tcl()
        .args(args)
        .args(["--fail-on", "error"])
        .output()
        .unwrap();
    assert_eq!(default.status.code(), Some(1));
    assert!(errors_only.status.success());
    assert_eq!(default.stdout, errors_only.stdout);
}

#[test]
fn lint_can_bypass_source_suppressions_without_bypassing_flags() {
    let source = "# tcl-lsp: disable=E208\n# noqa: W210\nputs $missing\nregexp {prefix(} test\n";
    let args = ["lint", "--json", "--source", source];
    let normal = tcl().args(args).output().unwrap();
    assert!(normal.status.success(), "{normal:?}");
    let audit = tcl()
        .args(args)
        .args(["--ignore-source-suppressions", "--disable", "W210"])
        .output()
        .unwrap();
    assert_eq!(audit.status.code(), Some(1), "{audit:?}");
    let report: serde_json::Value = serde_json::from_slice(&audit.stdout).unwrap();
    let findings = report[0]["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{report}");
    assert_eq!(findings[0]["code"], "E208");
    assert_eq!(findings[0]["line"], 4);
    assert_eq!(findings[0]["column"], 15);
    let show_both = tcl()
        .args(args)
        .arg("--ignore-source-suppressions")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&show_both.stdout).unwrap();
    assert!(
        report[0]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| { row["code"] == "W210" && row["line"] == 3 }),
        "{report}"
    );
}

#[test]
fn diag_scans_custom_extensions_in_order_across_inputs() {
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
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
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

    let invalid = tcl()
        .args(["diag", "--extension", "../custom"])
        .arg(&scratch.0)
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2), "{invalid:?}");
}

#[test]
fn diag_anchors_puts_arity_at_the_first_invalid_argument() {
    let scratch = Scratch::new("puts-surplus-mode");
    scratch.write(
        "puts.tcl",
        concat!(
            "puts a b c\n",
            "puts a b c d\n",
            "puts stdout text nonewline\n",
            "puts stdout text nonewline extra\n",
            "puts stdout text nonew\n",
            "puts stdout text nonew extra\n",
            "puts stdout text -nonewline\n",
            "puts -nonewline stdout text\n",
            "puts -nonewline stdout text extra\n",
            "puts -nonew stdout text\n",
            "puts -nonew stdout text extra\n",
            "puts -nonew text\n",
            "puts -nonewline\n",
            "close stdout extra\n",
            "set x y z\n",
            "regexp -start 0 -- {a} a\n",
            "puts stdout text {*}$argv\n",
            "set mode -nonewline\n",
            "puts $mode stdout ok\n",
            "puts {*}{-nonewline stdout expanded}\n",
        ),
    );
    let path = scratch.0.join("puts.tcl");
    let path = path.to_str().expect("UTF-8 path");
    for (dialect, legacy_tail) in [("tcl8.6", true), ("tcl9.0", false)] {
        let output = run_tcl_allow_failure(&["diag", "--json", "--dialect", dialect, path]);
        let actual: Vec<_> = diag_positioned_rows(&output)
            .into_iter()
            .filter(|(_, code, _, _)| matches!(code.as_str(), "E002" | "E003" | "E005"))
            .collect();

        let mut positions = vec![(1, 10), (2, 10)];
        if legacy_tail {
            positions.push((4, 28));
        } else {
            positions.extend([(3, 18), (4, 18)]);
        }
        positions.extend([
            (5, 18),
            (6, 18),
            (7, 18),
            (9, 29),
            (10, 20),
            (11, 20),
            (15, 9),
        ]);
        let expected: Vec<_> = positions
            .into_iter()
            .map(|(line, column)| row("puts.tcl", "E003", line, column))
            .collect();
        assert_eq!(actual, expected, "{dialect}");
    }
}

/// Regression for #2365: a `# tcl-lsp: stub` line outside a stubs block
/// declares nothing, and `W153` marks that line beside the call's `W123`. A
/// bare `# stub` comment is prose, a declaration inside a block is silent, and
/// the same text inside braced data is not a comment.
#[test]
fn diag_marks_a_stub_declaration_outside_its_block() {
    let stub = "stub db_eval {sql script:body}";
    let call = "proc p {} {\n    db_eval {select 1} {puts row}\n}\np\n";
    let rows = |source: &str| -> Vec<(String, u64, u64)> {
        diag_positioned_rows(&run_tcl_allow_failure(&[
            "diag",
            "--json",
            "--dialect",
            "tcl8.6",
            "--source",
            source,
        ]))
        .into_iter()
        .map(|(_, code, line, column)| (code, line, column))
        .collect()
    };
    let at = |code: &str, line: u64, column: u64| (code.to_owned(), line, column);
    assert_eq!(
        rows(&format!("# tcl-lsp: {stub}\n{call}")),
        vec![at("W123", 3, 5), at("W153", 1, 1)],
    );
    assert_eq!(rows(&format!("# {stub}\n{call}")), vec![at("W123", 3, 5)]);
    for expr_stub in ["stub expr-func sizeof 1", "stub expr-op contains 2"] {
        assert_eq!(
            rows(&format!("# tcl-lsp: {expr_stub}\nputs ok\n")),
            vec![at("W153", 1, 1)],
            "{expr_stub}"
        );
    }
    assert_eq!(
        rows(&format!(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: {stub}\n# tcl-lsp: stubs-end\n{call}"
        )),
        vec![],
    );
    assert_eq!(
        rows(&format!("set help {{\n# tcl-lsp: {stub}\n}}\nputs $help\n")),
        vec![],
        "braced data is not a comment"
    );
    assert_eq!(
        rows(&format!(
            "proc q {{}} {{\n    # tcl-lsp: {stub}\n    return\n}}\nq\n"
        )),
        vec![at("W153", 2, 5)],
        "a comment in a procedure body is a comment"
    );
    assert_eq!(
        rows(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub wrapper {script:body}\n# tcl-lsp: stubs-end\n\
             wrapper {\n# tcl-lsp: stub missing {}\nmissing\n}\n"
        ),
        vec![at("W123", 6, 1), at("W153", 5, 1)],
        "a comment in a body a stub declares is a comment"
    );
}

/// #2613 (a): a proc another input defines, or a literal `source` target
/// does, is known, and a call to it is checked against its signature.
/// tclsh 8.6.18 / 9.0.4: `helper 1 2` fails `wrong # args: should be
/// "helper x"`.
#[test]
fn diag_shares_procs_across_inputs_and_sourced_files() {
    let scratch = Scratch::new("issue2613a");
    scratch.write("plib.tcl", "proc helper {x} { return $x }\n");
    scratch.write("papp.tcl", "source plib.tcl\nhelper 1\nhelper 1 2\n");
    let expected = vec![row("papp.tcl", "E003", 3, 1)];
    // The sourced file alone, then both named.
    assert_eq!(diag_rows_in(&scratch, &["papp.tcl"]), expected);
    assert_eq!(diag_rows_in(&scratch, &["papp.tcl", "plib.tcl"]), expected);
    // Named together without the `source`, the inputs are still one program.
    scratch.write("nosrc.tcl", "helper 1\nhelper 1 2\n");
    assert_eq!(
        diag_rows_in(&scratch, &["nosrc.tcl", "plib.tcl"]),
        vec![row("nosrc.tcl", "E003", 2, 1)]
    );
}

/// A helper that imports tcltest makes the bodies of the caller's tests
/// scripts: tclsh 8.6.18 and 9.0.5 fail both tests with `wrong # args`.
#[test]
fn diag_reads_test_bodies_when_a_helper_loads_tcltest() {
    let scratch = Scratch::new("helper-tcltest");
    scratch.write(
        "tools.tcl",
        "package require tcltest\nnamespace import ::tcltest::*\n\
         proc need v {package require other $v; namespace import -force ::other::*}\n",
    );
    let tests = "test a-1 {} {lindex} {}\ntest a-2 {} -body {\n    lindex\n}\n";
    scratch.write("a.test", &format!("source tools.tcl\n{tests}"));
    assert_eq!(
        diag_rows_in(&scratch, &["a.test"]),
        vec![row("a.test", "E002", 2, 14), row("a.test", "E002", 4, 5)]
    );
    // As in Tcl's `io.test` and `chanio.test`: the namespace of the tests
    // imports tcltest too, if it is not there yet.
    let guard = "if {\"::tcltest\" ni [namespace children]} {\n    \
                 package require tcltest\n    namespace import -force ::tcltest::*\n}\n";
    for (before, first) in [("", 7), (guard, 11)] {
        scratch.write(
            "inner.test",
            &format!("{before}namespace eval io {{\n{guard}source tools.tcl\n{tests}}}\n"),
        );
        assert_eq!(
            diag_rows_in(&scratch, &["inner.test"]),
            vec![
                row("inner.test", "E002", first, 14),
                row("inner.test", "E002", first + 2, 5)
            ],
            "{before}"
        );
    }
    // The project's own `test` is not tcltest's.
    scratch.write(
        "own.test",
        "source tools.tcl\nproc test args {}\ntest a-1 {} {lindex} {}\n",
    );
    assert_eq!(diag_rows_in(&scratch, &["own.test"]), vec![]);
}

/// A `package require` may define any command, so a test body gets no W123 with
/// one in the helper either. Outside the tests W123 stays, and a call in a test
/// is still checked against another file's procedure.
#[test]
fn diag_knows_that_a_test_helper_loads_packages() {
    let scratch = Scratch::new("helper-packages");
    scratch.write(
        "tools.tcl",
        "package require tcltest\nnamespace import ::tcltest::*\nproc one {a} {}\n",
    );
    scratch.write(
        "a.test",
        "source tools.tcl\n\
         mistyped 1\n\
         test a-1 {} -setup {\n    matrix m\n} -body {\n    m add\n    one\n    one 1 2\n\
         } -cleanup {m destroy}\n\
         test a-2 {} {\n    test a-3 {} {m add} {}\n    m add\n} [absent]\n\
         test a-4 {} -body {\n    lindex\n    string length a b\n}\n",
    );
    assert_eq!(
        diag_rows_in(&scratch, &["a.test"]),
        vec![
            row("a.test", "E002", 7, 5),
            row("a.test", "E002", 15, 5),
            row("a.test", "E003", 8, 5),
            row("a.test", "E003", 16, 21),
            row("a.test", "W123", 2, 1),
            row("a.test", "W123", 13, 4),
        ]
    );
    // A read of an unset variable is still found in a test body.
    scratch.write(
        "w.test",
        "source tools.tcl\ntest a-1 {} -body {\n    set v 1; unset v\n    set r $v\n}\n",
    );
    assert_eq!(
        diag_rows_in(&scratch, &["w.test"]),
        vec![row("w.test", "W210", 4, 11)]
    );
    // Without tcltest the helper's packages say nothing about this file.
    scratch.write("tools.tcl", "package require http\n");
    scratch.write("b.tcl", "source tools.tcl\nmistyped 1\n");
    assert_eq!(
        diag_rows_in(&scratch, &["b.tcl"]),
        vec![row("b.tcl", "W123", 2, 1)]
    );
}

/// A call in a test body counts when a procedure of another file is judged:
/// `mode` gets 1 and 2, so its condition isn't always true.
#[test]
fn diag_counts_calls_in_the_test_bodies_of_another_input() {
    let scratch = Scratch::new("test-body-calls");
    scratch.write(
        "lib.tcl",
        "proc mode {level} {\n    if {$level == 1} {\n        return one\n    }\n    \
         return other\n}\nputs [mode 1]\n",
    );
    let imports = "package require tcltest\nnamespace import ::tcltest::*\n";
    let test = "source lib.tcl\ntest a-1 {} {mode 2} other\n";
    scratch.write("tools.tcl", imports);
    scratch.write("helper.test", &format!("source tools.tcl\n{test}"));
    scratch.write("direct.test", &format!("{imports}{test}"));
    for file in ["helper.test", "direct.test"] {
        assert_eq!(diag_rows_in(&scratch, &["lib.tcl", file]), vec![], "{file}");
    }
}

/// #3628: an input that never runs with the others doesn't judge their
/// calls. `tclsh shape.tcl` (8.6.18 / 9.0.5) prints `<1>`: `wrap` is the
/// imported one, whatever `html.tcl` defines.
#[test]
fn diag_ignores_the_signatures_of_an_unrelated_input() {
    let scratch = Scratch::new("issue3628");
    scratch.write(
        "shape.tcl",
        "namespace eval ::shape::types {}\n\
         proc ::shape::wrap {v} {return <$v>}\n\
         proc ::shape::add {ns} {namespace eval $ns {namespace import ::shape::wrap}}\n\
         namespace eval ::shape {namespace export wrap}\n\
         source types.tcl\n\
         ::shape::add ::shape::types\n\
         puts [::shape::types::make 1]\n",
    );
    scratch.write(
        "types.tcl",
        "proc ::shape::types::make {v} {return [wrap $v]}\n",
    );
    scratch.write(
        "html.tcl",
        "proc wrap {content gi} {return \"<$gi>$content</$gi>\"}\n",
    );
    assert_eq!(
        diag_rows_in(&scratch, &["shape.tcl", "types.tcl", "html.tcl"]),
        vec![]
    );
}

#[cfg(unix)]
#[test]
fn diag_uses_the_current_absolute_source_for_dead_store_checks() {
    let scratch = Scratch::new("issue2953-source-bindings");
    let library = scratch
        .write("lib.tcl", "proc peek {} {upvar 1 s v; puts $v}\n")
        .canonicalize()
        .expect("canonical library path");
    let source = tcl_syntax::list::join_list(["source", library.to_str().expect("UTF-8 path")]);
    scratch.write(
        "main.tcl",
        &format!("{source}\nproc p {{}} {{set s 1; set s 2; peek}}\np\n"),
    );
    let dead_stores = || {
        diag_rows_in_with(&scratch, &["--dialect", "tcl8.6"], &["main.tcl"])
            .into_iter()
            .filter(|(_, code, _, _)| code == "W220")
            .collect::<Vec<_>>()
    };
    assert_eq!(dead_stores(), [row("main.tcl", "W220", 2, 16)]);

    // The source path and the caller stay identical, but the first store
    // now prints its value through the replacement, so it is observable.
    scratch.write(
        "lib.tcl",
        "rename ::set ::original_set\n\
         proc ::set {name value} {puts $value; uplevel 1 [list ::original_set $name $value]}\n\
         proc peek {} {upvar 1 s v; puts $v}\n",
    );
    assert!(dead_stores().is_empty());

    // Invoking a declaration loaded from disk can also replace the builtin.
    scratch.write(
        "lib.tcl",
        "proc setup {} {rename ::set ::original_set; \
         proc ::set {name value} {puts $value; uplevel 1 [list ::original_set $name $value]}}\n",
    );
    scratch.write(
        "main.tcl",
        &format!("{source}\nproc p {{}} {{set s 1; set s 2; puts $s}}\nsetup\np\n"),
    );
    assert!(dead_stores().is_empty());

    std::fs::remove_file(library).expect("remove sourced file");
    assert!(dead_stores().is_empty());
}

#[cfg(unix)]
#[test]
fn diag_workspace_requires_an_entry_for_source_binding_evidence() {
    let scratch = Scratch::new("issue2953-nested-source");
    let library = scratch
        .write("lib.tcl", "proc peek {} {upvar 1 s v; puts $v}\n")
        .canonicalize()
        .expect("canonical library path");
    let source = tcl_syntax::list::join_list(["source", library.to_str().expect("UTF-8 path")]);
    let main = scratch.write(
        "main.tcl",
        &format!("{source}\nproc p {{}} {{set s 1; set s 2; peek}}\np\n"),
    );
    let load_main = tcl_syntax::list::join_list(["source", main.to_str().expect("UTF-8 path")]);
    for invocation in [
        &load_main,
        &format!("list [{load_main}]"),
        &format!("if {{(\"x {{[{load_main}]}}\") ne \"\"}} {{}}"),
        &format!("proc run {{}} {{{load_main}}}; run"),
        &format!(
            "interp alias {{}} enter {{}} source; enter {{{}}}",
            main.display()
        ),
        &format!("set script {{{load_main}}}; eval $script"),
    ] {
        scratch.write(
            "driver.tcl",
            &format!(
                "proc observe {{command op}} {{if {{[lindex $command 1] eq \"s\"}} {{puts [lindex $command 2]}}}}\n\
                 trace add execution set enter observe\n{invocation}\n"
            ),
        );
        assert!(
            diag_rows_in_with(
                &scratch,
                &["--dialect", "tcl8.6"],
                &["driver.tcl", "main.tcl"]
            )
            .into_iter()
            .all(|(path, code, _, _)| path != "main.tcl" || code != "W220"),
            "{invocation}"
        );
    }
}

#[cfg(unix)]
#[test]
fn diag_workspace_keeps_a_trailing_namespace_separator_distinct() {
    let scratch = Scratch::new("issue2953-trailing-command-separator");
    let library = scratch
        .write("lib.tcl", "proc hello {} {}\n")
        .canonicalize()
        .expect("canonical library path");
    let source = tcl_syntax::list::join_list(["source", library.to_str().expect("UTF-8 path")]);
    scratch.write(
        "main.tcl",
        &format!(
            "{source}\nproc p {{}} {{set s 1; set s 2; puts $s}}\n\
             set auto_index(hello::) {{\n\
                 rename ::set ::original_set\n\
                 proc ::set {{name value}} {{puts $value; uplevel 1 ::original_set $name $value}}\n\
                 namespace eval hello {{}}\n\
                 proc hello:: {{}} {{}}\n\
             }}\nhello::\np\n"
        ),
    );
    assert!(
        diag_rows_in_with(&scratch, &["--dialect", "tcl8.6"], &["main.tcl"])
            .into_iter()
            .all(|(path, code, _, _)| path != "main.tcl" || code != "W220")
    );
}

/// A command the active dialect lacks is no W002 when another input defines
/// the proc the call resolves to: Jim's test files call
/// `::tcltest::cleanupTests`, which the `tcltest.tcl` they source defines, and
/// jimsh runs them cleanly. With no such definition the W002 stays.
#[test]
fn diag_drops_w002_for_a_proc_another_input_defines() {
    let scratch = Scratch::new("w002-cross-file");
    scratch.write(
        "tcltest.tcl",
        "namespace eval ::tcltest {}\nproc ::tcltest::cleanupTests {} {}\n",
    );
    scratch.write("case.test", "::tcltest::cleanupTests\n");
    let jim = ["--dialect", "jim"];
    assert_eq!(
        diag_rows_in_with(&scratch, &jim, &["case.test"]),
        vec![row("case.test", "W002", 1, 1)]
    );
    assert_eq!(
        diag_rows_in_with(&scratch, &jim, &["case.test", "tcltest.tcl"]),
        vec![]
    );
}

fn computed_source_call_rows(scratch: &Scratch) -> Vec<(String, String, u64, u64)> {
    // W300 and T100 are the separate security checks of a source argument.
    diag_rows_in(scratch, &["main.tcl"])
        .into_iter()
        .filter(|(_, code, _, _)| code != "W300" && code != "T100")
        .collect()
}

#[test]
fn diag_follows_computed_source_paths() {
    let scratch = Scratch::new("computed-source");
    scratch.write("lib.tcl", "proc helper {x} { return $x }\n");
    for (setup, source, line) in [
        ("", "[file join [file dirname [info script]] lib.tcl]", 3),
        ("set dir [file dirname [info script]]\n", "$dir/lib.tcl", 4),
        (
            "",
            "[file normalize [file join [file dirname [info script]] sub .. lib.tcl]]",
            3,
        ),
        ("", "[file join [file dirname $::argv0] lib.tcl]", 3),
    ] {
        scratch.write(
            "main.tcl",
            &format!("{setup}source {source}\nhelper 1\nhelper 1 2\n"),
        );
        assert_eq!(
            computed_source_call_rows(&scratch),
            vec![row("main.tcl", "E003", line, 1)],
            "{source}"
        );
    }
}

#[test]
fn diag_follows_computed_source_paths_from_sourced_files() {
    let scratch = Scratch::new("computed-source-transitive");
    scratch.write(
        "lib.tcl",
        "proc helper {x} { return $x }\nmissing_lib_command\n",
    );
    scratch.write("sub/local.tcl", "proc local_helper {x} { return $x }\n");
    for relay in 1..7 {
        scratch.write(
            &format!("sub/relay{relay}.tcl"),
            &format!(
                "source [file join [file dirname [info script]] relay{}.tcl]\n",
                relay + 1
            ),
        );
    }
    scratch.write(
        "sub/relay7.tcl",
        "source [file join [file dirname $::argv0] lib.tcl]\nsource $root/sub/local.tcl\n",
    );
    scratch.write(
        "main.tcl",
        "set root [file dirname [info script]]\nsource $root/sub/relay1.tcl\nhelper 1 2\nlocal_helper 1 2\n",
    );
    assert_eq!(
        computed_source_call_rows(&scratch),
        vec![row("main.tcl", "E003", 3, 1), row("main.tcl", "E003", 4, 1)]
    );
}

#[test]
fn diag_does_not_follow_ambiguous_source_paths() {
    let scratch = Scratch::new("computed-source-ambiguous");
    scratch.write("lib.tcl", "proc helper {x} { return $x }\n");
    scratch.write(
        "main.tcl",
        "set dir [file dirname [info script]]\nset dir [file join $dir missing]\nsource $dir/lib.tcl\nhelper 1\n",
    );
    assert_eq!(
        computed_source_call_rows(&scratch),
        vec![row("main.tcl", "W123", 4, 1)]
    );
}

#[test]
fn diag_does_not_follow_a_source_path_assigned_later() {
    let scratch = Scratch::new("computed-source-late");
    scratch.write("lib.tcl", "proc helper {x} { return $x }\n");
    scratch.write(
        "main.tcl",
        "source $dir/lib.tcl\nset dir [file dirname [info script]]\nhelper 1\n",
    );
    assert!(computed_source_call_rows(&scratch).contains(&row("main.tcl", "W123", 3, 1)));
}

/// #2613 (b): an instance of a class another file creates is checked
/// against that class: W308 for a method it lacks, E002 for a short call,
/// and no W123 on the class command or W307 on the instance. tclsh 8.6.18 /
/// 9.0.4: `unknown method "nosuch": must be destroy or put`, `wrong # args:
/// should be "::oo::Obj12 put k"`.
#[test]
fn diag_checks_instances_of_a_class_another_file_creates() {
    let scratch = Scratch::new("issue2613b");
    scratch.write(
        "lib.tcl",
        "oo::class create Store {\n    method put {k} { return $k }\n}\n",
    );
    scratch.write(
        "app.tcl",
        "source lib.tcl\nset s [Store new]\n$s put a\n$s nosuch\n$s put\n",
    );
    scratch.write("ok.tcl", "source lib.tcl\nset s [Store new]\n$s put a\n");
    assert_eq!(
        diag_rows_in(&scratch, &["app.tcl", "ok.tcl"]),
        vec![row("app.tcl", "E002", 5, 1), row("app.tcl", "W308", 4, 4)]
    );
}

/// #2613 (b)'s abstentions: what makes a same-file class unknowable makes a
/// foreign one unknowable too — an `unknown` method, a superclass no file
/// writes, a filter, a class created twice — and an `oo::define` in another
/// file adds and exports members rather than being lost. tclsh 8.6.18 /
/// 9.0.4 run `$s anything` clean under the `unknown` method and under the
/// filter, and fail only `$s extra 1` (`wrong # args: should be
/// "::oo::Obj12 extra a b"`) in the extended class.
#[test]
fn diag_keeps_every_abstention_for_a_foreign_class() {
    let scratch = Scratch::new("issue2613-abstain");
    let app = "source lib.tcl\nset s [Store new]\n$s anything\n";
    for (i, lib) in [
        "oo::class create Store { method unknown {args} {} }\n",
        "oo::class create Store { superclass Elsewhere }\n",
        "oo::class create Store { filter f; method f {args} { return } }\n",
    ]
    .into_iter()
    .enumerate()
    {
        let dir = Scratch::new(&format!("issue2613-abstain-{i}"));
        dir.write("lib.tcl", lib);
        dir.write("app.tcl", app);
        assert!(
            !diag_rows_in(&dir, &["app.tcl"])
                .iter()
                .any(|(_, code, _, _)| code == "W308"),
            "{lib}"
        );
    }
    // Created in two files: which one a call meets is not knowable.
    scratch.write("a.tcl", "oo::class create Store { method put {k} {} }\n");
    scratch.write("b.tcl", "oo::class create Store { method put {a b} {} }\n");
    scratch.write("twice.tcl", "set s [Store new]\n$s put 1\n$s put 1 2\n");
    assert!(
        diag_rows_in(&scratch, &["twice.tcl", "a.tcl", "b.tcl"])
            .iter()
            .all(|(file, _, _, _)| file != "twice.tcl")
    );
    // An `oo::define` in a third file exports `Hidden` and adds `extra`.
    scratch.write(
        "lib.tcl",
        "oo::class create Store {\n    method put {k} {}\n    method Hidden {} {}\n}\n",
    );
    scratch.write(
        "ext.tcl",
        "oo::define Store {\n    export Hidden\n    method extra {a b} {}\n}\n",
    );
    scratch.write(
        "use.tcl",
        "source lib.tcl\nsource ext.tcl\nset s [Store new]\n$s Hidden\n$s extra 1 2\n$s extra 1\n",
    );
    assert_eq!(
        diag_rows_in(&scratch, &["use.tcl"]),
        vec![row("use.tcl", "E002", 6, 1)]
    );
}

/// `lset x 3 Z` on a three-element list appends from Tcl 8.6 and raises
/// `list index out of range` on tclsh 8.4.20 and 8.5.19, so `tcl diag` reports
/// W231 only under those two dialects (#2428).
#[test]
fn diag_reports_an_lset_at_the_length_only_before_8_6() {
    let source = "set x {a b c}\nlset x 3 Z\nputs $x\n";
    for (dialect, reported) in [
        ("tcl8.4", true),
        ("tcl8.5", true),
        ("tcl8.6", false),
        ("tcl9.0", false),
        ("tcl9.1", false),
    ] {
        let output = String::from_utf8(run_tcl_allow_failure(&[
            "diag",
            "--dialect",
            dialect,
            "--source",
            source,
        ]))
        .expect("utf-8 output");
        assert_eq!(output.contains("W231"), reported, "{dialect}: {output}");
    }
}

/// A procedure the load runs both before and after a widget is created reads
/// the widget at the later run: `catch` absorbs the early `invalid command
/// name`, and the later run reaches `eval` with the entry's text.
#[test]
fn diag_reports_the_receiver_a_later_run_reads() {
    let source = "proc read_input {} {\n    set value [.user get]\n    eval $value\n}\ncatch {read_input}\nentry .user\nread_input\n";
    for prelude in ["", "package require Tk\n"] {
        let source = format!("{prelude}{source}");
        let line = 3 + u64::from(!prelude.is_empty());
        let rows = diag_positioned_rows(&run_tcl_allow_failure(&[
            "diag",
            "--json",
            "--dialect",
            "tcl8.6",
            "--source",
            &source,
        ]));
        let taints: Vec<_> = rows
            .iter()
            .filter(|(_, code, _, _)| code == "T100")
            .map(|(_, _, line, column)| (*line, *column))
            .collect();
        assert_eq!(taints, [(line, 10)], "{source:?}: {rows:?}");
    }
}

/// `open` runs a command only for a fileName that begins with `|`, which a
/// `[file normalize]` result, or a literal relative name joined onto one,
/// cannot carry from Tcl 8.5 on, so neither W103 nor T100 reports it there.
/// Tcl 8.4 expands `~` from `HOME` while normalising, so both stay on, as
/// they do for a path joined onto the raw argument or one passed through a
/// user proc that replaced `file`.
#[test]
fn diag_trusts_a_normalised_open_path_from_8_5() {
    let normalised = "set d [file normalize [lindex $argv 0]]\nset f [open [file join $d out.txt] w]\nclose $f\n";
    let raw = "set d [lindex $argv 0]\nset f [open [file join $d out.txt] w]\nclose $f\n";
    let replaced = "proc file {sub path} {return $path}\nset f [open [file normalize [lindex $argv 0]] w]\nclose $f\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for (source, reported) in [
            (normalised, dialect == "tcl8.4"),
            (raw, true),
            (replaced, true),
        ] {
            let messages =
                diag_messages(&["diag", "--json", "--dialect", dialect, "--source", source]);
            for code in ["W103 ", "T100 "] {
                assert_eq!(
                    messages.iter().any(|message| message.starts_with(code)),
                    reported,
                    "{dialect} {code}for {source:?}: {messages:?}"
                );
            }
        }
    }
}

/// A `subst` whose switch word the analyser proves is read as that switch
/// wherever the call runs. Each of the issue's forms, a statement, an
/// assigned word, a `return` value and an argument, warns of `[cmd]` alone and
/// advises `-nocommands` at its template word, as tclsh 8.4 to 9.1 run each
/// form with commands and without variables. The literal switch reads alike.
/// A parameter switch stays unread (#2451).
#[test]
fn diag_reads_a_proven_subst_switch_in_a_command_substitution() {
    let source = "proc f {x} { set opt -novariables; subst $opt $x }\n\
                  proc g {x} { set opt -novariables; set r [subst $opt $x] }\n\
                  proc p {t} { set opt -novariables; return [subst $opt $t] }\n\
                  proc q {t} { set opt -novariables; puts [subst $opt $t] }\n\
                  proc lit {t} { set r [subst -novariables $t] }\n\
                  proc par {opt t} { set r [subst $opt $t] }\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let report: serde_json::Value = serde_json::from_slice(&run_tcl_allow_failure(&[
            "diag",
            "--json",
            "--dialect",
            dialect,
            "--source",
            source,
        ]))
        .expect("diag JSON");
        let rows: Vec<(u64, u64, bool)> = report[0]["diagnostics"]
            .as_array()
            .expect("diagnostics")
            .iter()
            .filter(|d| d["code"] == "W102")
            .map(|d| {
                let message = d["message"].as_str().expect("message");
                (
                    d["line"].as_u64().expect("line"),
                    d["column"].as_u64().expect("column"),
                    message.contains("Add -nocommands"),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (1, 47, true),
                (2, 54, true),
                (3, 55, true),
                (4, 53, true),
                (5, 42, true),
                (6, 38, false),
            ],
            "{dialect}"
        );
    }
}

/// The transform verbs auto-detect a document's dialect, so an iRule folds
/// the same with and without an explicit `--dialect`.
///
/// If `dialect_or_default()` fell back to `tcl8.6` whenever the flag was
/// absent, the optimiser would run the file as plain Tcl: `contains` would
/// not be an operator, the condition would never fold, and no `O101` would
/// be reported.
#[test]
fn opt_detects_the_irules_dialect_without_the_flag() {
    let input = fixtures_dir().join("wordOperator.irule");
    let detected =
        String::from_utf8(run_tcl(&["opt", input.to_str().unwrap()])).expect("utf-8 output");
    let explicit = String::from_utf8(run_tcl(&[
        "opt",
        "--dialect",
        "f5-irules",
        input.to_str().unwrap(),
    ]))
    .expect("utf-8 output");
    assert!(
        detected.contains("O112") && detected.contains("HTTP::respond 200"),
        "the detected dialect must fold the word-operator condition: {detected}"
    );
    assert_eq!(
        detected, explicit,
        "detection must produce exactly what --dialect f5-irules produces"
    );
}

/// The control for [`opt_detects_the_irules_dialect_without_the_flag`]: the
/// same condition in plain Tcl source stays plain Tcl, where `contains` is not
/// an operator and nothing folds.
#[test]
fn opt_leaves_a_word_operator_alone_in_plain_tcl() {
    let out = String::from_utf8(run_tcl(&[
        "opt",
        "--source",
        "set x \"abcdef\"\nif {$x contains \"cd\"} { puts hit }",
    ]))
    .expect("utf-8 output");
    assert!(
        !out.contains("if {1}"),
        "plain Tcl has no `contains` operator, so the condition must not fold: {out}"
    );
}

/// #2356: an iRules `when` body runs in `::`, the namespace it was lowered in,
/// so a `set` in one handler leaves the command bindings every other body
/// resolves exact, and the `expr` still folds.
#[test]
fn opt_keeps_an_irule_fold_beside_a_set_in_another_handler() {
    let body = "    uplevel 1 [list log local0. hi]\n    log local0. [expr {2 * 3}]\n";
    let handler = format!("when HTTP_REQUEST {{\n{body}}}\n");
    let procedure = format!("proc p {{}} {{\n{body}}}\n");
    for (label, source) in [
        ("handler", handler.clone()),
        (
            "handler, set in another handler",
            format!("{handler}when CLIENT_ACCEPTED {{\n    set v 1\n}}\n"),
        ),
        (
            "proc",
            format!("{procedure}when HTTP_REQUEST {{\n    call p\n}}\n"),
        ),
        (
            "proc, set in the calling handler",
            format!("{procedure}when HTTP_REQUEST {{\n    set v 1\n    call p\n}}\n"),
        ),
    ] {
        let out = String::from_utf8(run_tcl(&[
            "opt",
            "--profile",
            "full",
            "--dialect",
            "f5-irules",
            "--source",
            &source,
        ]))
        .expect("utf-8 output");
        assert!(
            out.contains("log local0. 6") && out.contains("O101"),
            "{label}: the `expr {{2 * 3}}` must fold: {out}"
        );
    }
}

/// Companion to #2120: fixing the cross-file fold must not change what the
/// output *is*. README and `kcs-feature-tcl-verb-cli` document
/// `tcl opt src/ -o build/optimised.tcl` as optimising a tree "into one
/// output script", so the rendered text stays a program: no `# file:` banner
/// may precede it, or a leading `#!` is pushed off byte zero and the result
/// is no longer executable. Per-file attribution belongs in the trailing
/// comment block, which cannot corrupt the script.
#[test]
fn opt_over_several_inputs_keeps_the_first_shebang_at_byte_zero() {
    let out = String::from_utf8(run_tcl(&[
        "opt",
        "--source",
        "#!/usr/bin/env tclsh\nset a [expr {1 + 1}]\nputs $a",
        "--source",
        "set b [expr {2 + 2}]\nputs $b",
    ]))
    .expect("utf-8 output");
    assert!(
        out.starts_with("#!/usr/bin/env tclsh"),
        "the first input's shebang must stay at byte 0 so the bundled script \
         is still executable: {out}"
    );
    // The attribution still has to be somewhere — in the comment block.
    assert!(
        out.contains("# optimised:"),
        "the rewrite summary must still be reported: {out}"
    );
}

/// Regression for #2120: `tcl opt` over several inputs used to concatenate
/// them into one program before optimising, so a `set` in the first file
/// could be constant-propagated into a read in the second and the first
/// file's now-"unused" store eliminated as dead — even though the two files
/// are never run in the same scope. Each input must be optimised on its own.
#[test]
fn opt_does_not_fold_a_store_across_a_file_boundary() {
    let out = String::from_utf8(run_tcl(&[
        "opt",
        "--source",
        "set shared_value 42",
        "--source",
        "puts $shared_value",
    ]))
    .expect("utf-8 output");
    assert!(
        out.contains("puts $shared_value"),
        "the second input never sees the first input's assignment at run \
         time, so the read must stay a variable read, not fold to a literal: \
         {out}"
    );
    assert!(
        !out.contains("puts 42"),
        "the old concatenating path forwarded the literal across the file \
         boundary: {out}"
    );
    assert!(
        out.contains("set shared_value 42"),
        "the first input's store must survive — it is not dead just because \
         a *different* file never reads it: {out}"
    );
    assert!(
        !out.contains("O109"),
        "the old path eliminated the store as a dead store once the fold \
         made it look unused: {out}"
    );
}

/// Regression for #2366: `tcl opt` builds each pass's unit from the stub
/// declarations `tcl diag` reads — the inline block and, for a file input, the
/// nearest `<dialect>.tcl.stubs` sidecar — so a `-frame own` stub keeps the
/// local a later branch folds on.
#[test]
fn opt_reads_the_document_stub_declarations_diag_reads() {
    let body = "proc p {} {\n    set g 5\n    db_query {select 1}\n    \
                if {$g == 5} {puts five} else {puts other}\n}\np\n";
    let block = |flags: &str| {
        format!(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub db_query {{sql}}{flags}\n\
             # tcl-lsp: stubs-end\n{body}"
        )
    };
    let folds = |text: &str| text.contains("puts five") && !text.contains("puts other");
    for dialect in ["tcl8.6", "tcl9.0"] {
        let exact = block(" -frame own");
        let diag = String::from_utf8(run_tcl_allow_failure(&[
            "diag",
            "--source",
            &exact,
            "--dialect",
            dialect,
        ]))
        .expect("utf-8 output");
        assert!(diag.contains("I230"), "{diag}");
        let opt = |source: &str| {
            String::from_utf8(run_tcl(&[
                "opt",
                "--source",
                source,
                "--dialect",
                dialect,
                "--profile",
                "full",
            ]))
            .expect("utf-8 output")
        };
        let out = opt(&exact);
        assert!(folds(&out), "{out}");
        let out = opt(&block(""));
        assert!(
            !folds(&out),
            "a stub that states no frame still widens: {out}"
        );
    }

    let scratch = Scratch::new("opt-stub-sidecar");
    scratch.write("tcl9.0.tcl.stubs", "stub db_query {sql} -frame caller\n");
    scratch.write(
        "nested/tcl9.0.tcl.stubs",
        "stub db_query {sql} -frame own\n",
    );
    scratch.write("nested/case.tcl", body);
    let args = [
        "opt",
        "--dialect",
        "tcl9.0",
        "--profile",
        "full",
        "nested/case.tcl",
    ];
    let run = |args: &[&str]| {
        let output = run_tcl_in(&scratch.0, args);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).expect("utf-8 output")
    };
    let out = run(&args);
    assert!(
        folds(&out),
        "the nearest sidecar states its own frame: {out}"
    );
    scratch.write("nested/case.tcl", &block(" -frame caller"));
    let out = run(&args);
    assert!(
        !folds(&out),
        "the inline declaration wins over the sidecar: {out}"
    );
}

/// A stub that states `-frame own` or `-frame none`, with or without
/// `-pure`, keeps the caller's variables known after the call, in a
/// procedure and at the top level: `tcl diag` reports I230 on the branch that
/// becomes constant and `tcl opt` folds it. `-pure` alone states no frame
/// effect, so it widens like an unstated stub or `-frame caller` (#2524).
/// With `proc db_query {sql} {}` defined, tclsh 8.4.20 to 9.1.0 print `five`
/// for every program below.
#[test]
fn a_stubs_stated_frame_keeps_the_callers_variables() {
    let body = "set g 5\ndb_query {select 1}\nif {$g == 5} {puts five} else {puts other}\n";
    for (flags, keeps) in [
        (" -frame own", true),
        (" -frame none", true),
        (" -frame own -pure", true),
        (" -frame none -pure", true),
        (" -pure", false),
        ("", false),
        (" -frame caller", false),
    ] {
        let block = format!(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub db_query {{sql}}{flags}\n# tcl-lsp: stubs-end\n"
        );
        let indented: String = body.lines().flat_map(|line| ["    ", line, "\n"]).collect();
        for source in [
            format!("{block}{body}"),
            format!("{block}proc p {{}} {{\n{indented}}}\np\n"),
        ] {
            let diag = String::from_utf8(run_tcl_allow_failure(&[
                "diag",
                "--source",
                &source,
                "--dialect",
                "tcl8.6",
            ]))
            .expect("utf-8 output");
            assert_eq!(diag.contains("I230"), keeps, "{flags:?}\n{source}\n{diag}");
            let out = String::from_utf8(run_tcl(&[
                "opt",
                "--profile",
                "full",
                "--dialect",
                "tcl8.6",
                "--source",
                &source,
            ]))
            .expect("utf-8 output");
            assert_eq!(
                !out.contains("puts other"),
                keeps,
                "{flags:?}\n{source}\n{out}"
            );
        }
    }
}

/// Like [`run_tcl`] but tolerates a non-zero exit — `diag` returns 1 whenever
/// it reports a problem-severity finding, which is not a harness failure.
fn run_tcl_allow_failure(args: &[&str]) -> Vec<u8> {
    tcl()
        .args(args)
        .output()
        .expect("failed to spawn tcl binary")
        .stdout
}

/// `# noqa` silences a diagnostic for `tcl diag` exactly as it does in the
/// editor (`docs/kcs/kcs-howto-suppress-diagnostics.md`): the directive covers
/// the analyser families (`W210`) and the compiler-check families (`S100`)
/// alike, because both surfaces ask the one shared `line_suppressed` helper.
///
/// A comment that merely mentions the word is not a directive, so the finding
/// below it still fires.
///
/// The control is the same fixture with its directive lines stripped: every
/// code the markers silence must come back, or this test would pass on a
/// `diag` that had simply stopped reporting.
#[test]
fn diag_honours_noqa_directives_the_way_the_editor_does() {
    let fixture = fixtures_dir().join("noqaSuppression.tcl");
    let source = std::fs::read_to_string(&fixture).expect("fixture is readable");

    let marked = diag_messages(&["diag", "--json", fixture.to_str().unwrap()]);
    for silenced in [
        // `# noqa: W210` — the named analyser code.
        "suppressedByCode",
        // bare `# noqa` — every code on the following command.
        "suppressedByBareNoqa",
        // `# noqa: S100` — a compiler-check code from the other lift.
        "dictValue",
    ] {
        assert!(
            !marked.iter().any(|m| m.contains(silenced)),
            "a preceding noqa must silence the finding on `{silenced}`: {marked:?}"
        );
    }
    assert!(
        marked.iter().any(|m| m.contains("reportedWithoutAMarker")),
        "an unmarked W210 must still be reported: {marked:?}"
    );
    assert!(
        marked.iter().any(|m| m.contains("reportedBesideProse")),
        "a comment that only mentions the word is not a directive: {marked:?}"
    );
    assert!(
        marked.iter().any(|m| m.contains("otherDict")),
        "an unmarked S100 must still be reported: {marked:?}"
    );

    let unmarked: String = source
        .lines()
        .filter(|line| !line.trim_start().starts_with("# noqa"))
        .collect::<Vec<_>>()
        .join("\n");
    let without_markers = diag_messages(&["diag", "--json", "--source", &unmarked]);
    for reported in [
        "suppressedByCode",
        "suppressedByBareNoqa",
        "reportedWithoutAMarker",
        "reportedBesideProse",
        "dictValue",
        "otherDict",
    ] {
        assert!(
            without_markers.iter().any(|m| m.contains(reported)),
            "without its marker the finding on `{reported}` must fire: {without_markers:?}"
        );
    }
}

/// Every diagnostic message a `diag --json` run reports, across all its files.
fn diag_messages(args: &[&str]) -> Vec<String> {
    let report: serde_json::Value =
        serde_json::from_slice(&run_tcl_allow_failure(args)).expect("diag JSON");
    report
        .as_array()
        .expect("diag reports an array of files")
        .iter()
        .flat_map(|file| {
            file["diagnostics"]
                .as_array()
                .expect("diagnostics array")
                .iter()
                .map(|d| {
                    format!(
                        "{} {}",
                        d["code"].as_str().unwrap_or_default(),
                        d["message"].as_str().unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

const TCLLIB_PROVIDER_REQUIRES: &str = "\
package require tcl::chan::core\n\
package require tcl::chan::events\n\
package require tcl::transform::core\n\
package require fileutil::magic::filetype\n";

const TCLLIB_PROVIDER_USES: &str = "\
oo::class create ChannelBase {superclass ::tcl::chan::core}\n\
oo::class create ChannelEvents {superclass ::tcl::chan::events}\n\
oo::class create TransformBase {superclass ::tcl::transform::core}\n\
puts [expr {[fileutil::magic::filetype [info script]] ne \"\"}]\n";

#[test]
fn diag_accepts_tcllib_provider_requirements() {
    let source = format!(
        "{TCLLIB_PROVIDER_REQUIRES}{TCLLIB_PROVIDER_USES}\
         set core [::tcl::chan::core create ::AuditCore]\n\
         set events [::tcl::chan::events create ::AuditEvents]\n\
         set transform [::tcl::transform::core create ::AuditTransform]\n\
         puts [list $core $events $transform]\n"
    );
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let messages =
            diag_messages(&["diag", "--json", "--dialect", dialect, "--source", &source]);
        assert!(
            !messages.iter().any(|message| message.starts_with("W120 ")),
            "{dialect}: {messages:?}",
        );
    }
}

/// The `virtchannel_core` classes are `TclOO` classes: `create`, `new` and a
/// subclass's `create` take an object name, not the class's own (#3060).
#[test]
fn diag_accepts_tcllib_virtchannel_class_constructors() {
    let source = format!(
        "{TCLLIB_PROVIDER_REQUIRES}\
         oo::class create Handler {{superclass ::tcl::chan::events}}\n\
         set core [::tcl::chan::core create ::AuditCore]\n\
         set events [::tcl::chan::events create ::AuditEvents]\n\
         set transform [::tcl::transform::core create ::AuditTransform]\n\
         set made [list [::tcl::chan::core new] [tcl::chan::events new] [::tcl::transform::core new]]\n\
         set handler [Handler create ::AuditHandler]\n\
         puts [list [info object class $core] [info object class $events] \\
             [info object class $transform] $made [info object class $handler]]\n"
    );
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let messages =
            diag_messages(&["diag", "--json", "--dialect", dialect, "--source", &source]);
        let wrong: Vec<_> = messages
            .iter()
            .filter(|message| message.starts_with("E0") || message.starts_with("W120 "))
            .collect();
        assert!(wrong.is_empty(), "{dialect}: {messages:?}");
    }
}

/// A callback the document does not define may write any variable, but not
/// before the command that stores it has read its own words (#2453).
#[test]
fn diag_reads_a_proven_option_before_an_unread_callback_is_stored() {
    let option = "set o [string range -recordcommandxx 0 13]\n";
    let parse = "::bibtex::parse -command handle $o rec\n";
    let conflicts = |body: &str| {
        let source = format!("package require bibtex\n{body}");
        diag_messages(&["diag", "--json", "--dialect", "tcl8.6", "--source", &source])
            .iter()
            .filter(|m| m.starts_with("W147") || m.starts_with("W152"))
            .count()
    };
    let written = conflicts("::bibtex::parse -command handle -recordcommand rec\n");
    assert!(written > 0);
    assert_eq!(conflicts(&format!("{option}{parse}")), written);
    // Each body holds the value until a command that may run the callback.
    let option = "set o -recordcommand\n";
    for held in [
        format!("proc f {{}} {{\n{option}{parse}}}\n"),
        format!("namespace eval n {{\n{option}{parse}}}\n"),
        format!("oo::class create C {{method f {{}} {{\n{option}{parse}}}}}\n"),
        format!("proc f x {{\n{option}if {{$x}} {{puts a}}\nputs [string length b]\n{parse}}}\n"),
        format!("proc arm {{}} {{after 1 other}}\n{option}puts hi\n{parse}"),
    ] {
        assert_eq!(conflicts(&held), written, "{held}");
    }
    // The callback, a loop's earlier turn or a called body may have changed it.
    for unknown in [
        format!("namespace eval n {{\n{option}after 1 other\nupdate\n{parse}}}\n"),
        format!("proc arm {{}} {{after 1 other; update}}\n{option}set x [arm]\n{parse}"),
        format!(
            "proc arm {{}} {{after 1 other; update}}\n{option}if {{[arm] eq {{}}}} {{\n{parse}}}\n"
        ),
        format!(
            "proc arm {{}} {{after 1 other; update}}\n{option}::bibtex::parse -command [arm] $o rec\n"
        ),
        format!("trace add execution puts enter $h\n{option}puts hi\n{parse}"),
        format!("{option}after 100 other\nupdate\n{parse}"),
        format!("{option}while {{[incr n] < 3}} {{\n{parse}update\n}}\n"),
        format!("proc arm {{}} {{after 1 other; update}}\n{option}arm\n{parse}"),
    ] {
        assert_eq!(conflicts(&unknown), 0, "{unknown}");
    }
}

/// tclsh 8.6.18 / 9.0.5: `unknown method "frobnicate": must be create, destroy
/// or new`; `events` has `constructor {}` and rejects extra words, `core` and
/// `transform` ignore them; a method added with `oo::define` keeps its own
/// arity (#3138).
#[test]
fn diag_checks_tcllib_virtchannel_class_calls() {
    let wrong = format!(
        "{TCLLIB_PROVIDER_REQUIRES}\
         ::tcl::chan::core frobnicate a b\n\
         ::tcl::transform::core cre X\n\
         ::tcl::chan::events create ::E1 extra\n\
         ::tcl::chan::events new extra\n"
    );
    let extended = format!(
        "{TCLLIB_PROVIDER_REQUIRES}\
         oo::define ::tcl::chan::core method extra {{}} {{return 1}}\n\
         set o [::tcl::chan::core new]\n\
         $o extra 1 2\n\
         $o initialize a b\n"
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        let errors = |source: &str| {
            let mut found: Vec<String> =
                diag_messages(&["diag", "--json", "--dialect", dialect, "--source", source])
                    .into_iter()
                    .filter(|m| {
                        m.starts_with("E0") || m.starts_with("W001") || m.starts_with("W308")
                    })
                    .map(|m| m[..4].to_owned())
                    .collect();
            found.sort();
            found
        };
        assert_eq!(
            errors(&wrong),
            ["E003", "E003", "W001", "W001"],
            "{dialect}"
        );
        assert_eq!(errors(&extended), ["E003"], "{dialect}");
    }
}

/// tclsh 8.6.18 / 9.0.5 run each call: a class object extended in place
/// answers to more than its registry table lists (#3138).
#[test]
fn diag_accepts_methods_added_to_a_virtchannel_class_object() {
    let source = format!(
        "{TCLLIB_PROVIDER_REQUIRES}\
         oo::objdefine ::tcl::chan::core method made {{}} {{return 1}}\n\
         ::tcl::chan::core made\n\
         oo::define ::tcl::chan::events self method built {{}} {{return 1}}\n\
         ::tcl::chan::events built\n\
         foreach c {{::tcl::transform::core}} {{oo::objdefine $c method put {{}} {{}}}}\n\
         ::tcl::transform::core put\n\
         ::tcl::chan::core create ::Named extra\n"
    );
    let messages = diag_messages(&["diag", "--json", "--dialect", "tcl9.0", "--source", &source]);
    assert_eq!(messages, Vec::<String>::new());
}

/// `tcl::chan::cat` takes any number of channels, none included; tcllib 2.0
/// `cat.tcl` declares `args` (#3140).
#[test]
fn diag_accepts_tcl_chan_cat_without_channels() {
    let source =
        "package require tcl::chan::cat\nputs [tcl::chan::cat]\nputs [tcl::chan::cat a b]\n";
    let messages = diag_messages(&["diag", "--json", "--dialect", "tcl9.0", "--source", source]);
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn diag_suggests_actual_tcllib_provider_requirements() {
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let messages = diag_messages(&[
            "diag",
            "--json",
            "--dialect",
            dialect,
            "--source",
            TCLLIB_PROVIDER_USES,
        ]);
        let warnings: Vec<_> = messages
            .iter()
            .filter(|message| message.starts_with("W120 "))
            .collect();
        assert_eq!(warnings.len(), 4, "{dialect}: {messages:?}");
        for package in [
            "tcl::chan::core",
            "tcl::chan::events",
            "tcl::transform::core",
            "fileutil::magic::filetype",
        ] {
            let requirement = format!("`package require {package}`");
            assert!(
                warnings
                    .iter()
                    .any(|message| message.contains(&requirement)),
                "{dialect} {package}: {warnings:?}",
            );
        }
    }
}

/// A `.sslictcl` document terminated with lone `\r` must draw the same loader
/// findings as the `\n` form. `tclsh` ends a command at a bare CR, but the
/// lexer treats one as horizontal whitespace, so the loader has to read the
/// normalised analysis text — exactly as the server does before publishing
/// `SSLIC1xxx`. Without that, every declaration collapses into one command and
/// the CLI disagrees with the editor on a file the editor handles correctly.
#[test]
fn diag_reads_a_cr_terminated_sslictcl_document_the_way_the_editor_does() {
    let lf = "sslictcl 1\nsite-owner {a}\nrenewal-window {b}\ndeployment-note {c}\n";
    let cr = lf.replace('\n', "\r");

    let lf_codes = sslictcl_diag_rows("lf", lf);
    let cr_codes = sslictcl_diag_rows("cr", &cr);

    // Three unknown top-level words, each preserved as an extension on its own
    // line — the whole point of the vocabulary's forwards-compatibility rule.
    assert_eq!(
        lf_codes,
        vec![
            ("SSLIC1101".to_owned(), 2),
            ("SSLIC1101".to_owned(), 3),
            ("SSLIC1101".to_owned(), 4),
        ],
        "the `\\n` form is the reference reading"
    );
    assert_eq!(
        cr_codes, lf_codes,
        "a lone-CR document must read identically to the `\\n` one"
    );
}

/// `tcl diag` runs the source-text pass the editor publishes, so a style
/// finding is not something you have to open an editor to see.
///
/// W111 / W112 / W115 / W118 come from the same `source_style` orchestrator the
/// server's style lift calls, and the byte-backed W107 / W109 ride with them.
#[test]
fn diag_reports_the_source_style_findings_the_editor_publishes() {
    let messages = diag_messages(&["diag", "--json", "--source", "set x 1   \nset y $x\n"]);
    assert!(
        messages.iter().any(|m| m.starts_with("W112")),
        "trailing whitespace must be reported: {messages:?}"
    );

    let long = format!("set x \"{}\"\nputs $x\n", "a".repeat(200));
    let long_messages = diag_messages(&["diag", "--json", "--source", &long]);
    assert!(
        long_messages.iter().any(|m| m.starts_with("W111")),
        "an over-long line must be reported: {long_messages:?}"
    );
}

/// A top-of-file `# tcl-lsp: disable=…` silences a code for every pass, not
/// only the analyser's own.
///
/// The analyser folds the directive into its internal disabled set, so its
/// codes obeyed it already; the source-text and compiler-check passes are
/// filtered by the caller, which is where the directive has to reach them.
#[test]
fn diag_honours_a_file_directive_across_every_pass() {
    let source = "# tcl-lsp: disable=W112\nset x 1   \nputs $x\n";
    let messages = diag_messages(&["diag", "--json", "--source", source]);
    assert!(
        !messages.iter().any(|m| m.starts_with("W112")),
        "a file-level directive must silence the style pass too: {messages:?}"
    );

    let without = diag_messages(&["diag", "--json", "--source", "set x 1   \nputs $x\n"]);
    assert!(
        without.iter().any(|m| m.starts_with("W112")),
        "without the directive the same document reports it: {without:?}"
    );
}

/// A file whose bytes are not UTF-8 text reports the integrity code alone, and
/// a file-level directive silences it by name or by the `*` wildcard.
///
/// `*` is the spelling `# tcl-lsp: disable=*` records, and it governs this
/// family as it governs every other. The document below is NUL-interleaved,
/// which is what makes the analysis abstain: everything derived from the
/// decoded text would describe positions the file does not have.
#[test]
fn diag_honours_a_file_directive_on_an_abstaining_document() {
    let nul_run = "\u{0}".repeat(80);
    let plain = format!("set x 1\n{nul_run}");
    let by_name = format!("# tcl-lsp: disable=W109\nset x 1\n{nul_run}");
    let by_wildcard = format!("# tcl-lsp: disable=*\nset x 1\n{nul_run}");

    let plain_rows = tcl_diag_rows("abstain-plain", &plain);
    assert_eq!(
        plain_rows
            .iter()
            .map(|(code, _)| code.as_str())
            .collect::<Vec<_>>(),
        ["W109"],
        "an abstaining document reports the integrity code and nothing else"
    );
    assert!(
        tcl_diag_rows("abstain-named", &by_name).is_empty(),
        "`disable=W109` must silence it"
    );
    assert!(
        tcl_diag_rows("abstain-wildcard", &by_wildcard).is_empty(),
        "`disable=*` must silence it too"
    );
}

/// The rows a lone-CR document and its `\n` twin must agree on: everything
/// except `W118`, the one lint whose subject *is* the line terminators.
fn without_line_ending_lint(rows: &[(String, u64)]) -> Vec<(String, u64)> {
    rows.iter()
        .filter(|(code, _)| code != "W118")
        .cloned()
        .collect()
}

/// Every code on the `tcl diag` path, not only `SSLIC1xxx`, must read the
/// analysis form of a lone-CR document.
///
/// If the analyser and compiler-checks passes read the raw bytes instead
/// (even with the loader branch normalising for itself), that diverges from
/// the editor twice over: the lexer treats a bare `\r` as horizontal
/// whitespace, so the whole file parses as one command — inventing findings
/// and hiding real ones — and `LineIndex` starts a line only after a `\n`,
/// so whatever survives is reported at line 1.
///
/// The reproducer is an unclosed bracket on the second line.
#[test]
fn diag_reads_a_cr_terminated_tcl_document_the_way_the_editor_does() {
    let lf = "set a 1\nset b [\nputs $a\n";
    let cr = lf.replace('\n', "\r");

    let lf_rows = tcl_diag_rows("lf", lf);
    let cr_rows = tcl_diag_rows("cr", &cr);

    assert!(
        lf_rows.contains(&("E201".to_owned(), 2)),
        "the `\\n` form is the reference reading: {lf_rows:?}"
    );
    assert_eq!(
        without_line_ending_lint(&cr_rows),
        without_line_ending_lint(&lf_rows),
        "a lone-CR document must read identically to the `\\n` one"
    );
    // The terminators themselves are the one legitimate difference: the CR form
    // is not the expected `\n`, so it earns the W118 its twin cannot.
    assert!(
        cr_rows.iter().any(|(code, _)| code == "W118"),
        "the CR form's terminators must be reported: {cr_rows:?}"
    );
    assert!(
        !lf_rows.iter().any(|(code, _)| code == "W118"),
        "the `\\n` form's terminators are the expected ones: {lf_rows:?}"
    );
    // The two specific ways the raw form diverged, named so a regression is
    // legible rather than just "the vectors differ". W118 is exempt: it is a
    // whole-file verdict anchored at the top of the document, not a finding
    // about the line it sits on.
    assert!(
        without_line_ending_lint(&cr_rows)
            .iter()
            .all(|(_, line)| *line > 1),
        "no finding may collapse onto line 1: {cr_rows:?}"
    );
    assert!(
        !cr_rows.iter().any(|(code, _)| code == "E003"),
        "parsing the file as one command invents an arity error: {cr_rows:?}"
    );
}

/// Dialect *detection* must read the analysis form too.
///
/// `detect_dialect`'s directive, shebang and version-guard tiers scan by line,
/// and Rust's `lines()` splits on `\n` only, so on the raw form of an old-Mac
/// document the whole file is line 1 and those tiers see nothing. The document
/// below is routed to `f5-irules` by its content, and under the wrong dialect
/// `when` and `HTTP::uri` are unknown commands.
#[test]
fn diag_detects_the_dialect_of_a_cr_terminated_document() {
    let lf = "# ordinary header\nwhen HTTP_REQUEST {\n    set u [HTTP::uri]\n}\n";
    let cr = lf.replace('\n', "\r");

    let lf_rows = tcl_diag_rows("dialect-lf", lf);
    let cr_rows = tcl_diag_rows("dialect-cr", &cr);

    assert_eq!(
        without_line_ending_lint(&cr_rows),
        without_line_ending_lint(&lf_rows),
        "the dialect a lone-CR document resolves to must match its `\\n` twin"
    );
    assert!(
        !cr_rows.iter().any(|(code, _)| code == "W123"),
        "resolving as generic Tcl makes the iRules commands unknown: {cr_rows:?}"
    );
}

/// The cross-file evidence scans must read the analysis form too.
///
/// `tcl diag a.tcl b.tcl` is one compilation: the declared-procedure set
/// and the call-site scan decide what may be folded. On the raw form of a
/// lone-CR pair both scans parse each file as one command, so the caller in the
/// second file is invisible and the fold the pair should retract survives.
///
/// This is `diag_shares_call_sites_across_inputs` over the same fixtures with
/// every `\n` rewritten to `\r`. The library alone folds nothing, as no file
/// on its own holds every caller (#2134); beside a file that also passes
/// `prod`, its own agreeing calls fold only if its declarations and calls were
/// read from the analysis form.
#[test]
fn diag_shares_call_sites_across_cr_terminated_inputs() {
    let lib = std::fs::read_to_string(fixtures_dir().join("issue977Lib.tcl")).expect("lib fixture");
    let main =
        std::fs::read_to_string(fixtures_dir().join("issue977Main.tcl")).expect("main fixture");

    let alone = multi_file_diag_text("cr-alone", &[("issue977Lib.tcl", &lib.replace('\n', "\r"))]);
    assert!(
        !alone.contains("I230"),
        "a file on its own does not hold every caller of its procedures: {alone}"
    );
    let agreed = multi_file_diag_text(
        "cr-agreeing",
        &[
            ("issue977Lib.tcl", &lib.replace('\n', "\r")),
            (
                "agreeing.tcl",
                "source issue977Lib.tcl\rissue977_helper prod\r",
            ),
        ],
    );
    assert!(
        agreed.contains("I230"),
        "every caller the two CR-terminated inputs hold passes \"prod\": {agreed}"
    );
    let together = multi_file_diag_text(
        "cr-together",
        &[
            ("issue977Lib.tcl", &lib.replace('\n', "\r")),
            ("issue977Main.tcl", &main.replace('\n', "\r")),
        ],
    );
    assert!(
        !together.contains("I230"),
        "the `dev` call in the second file must be visible on the CR form too: {together}"
    );
}

#[test]
fn diag_keeps_unknown_foreach_element_representations_open() {
    let scratch = Scratch::new("foreach-element-representations");
    let numeric = scratch.write(
        "numeric.tcl",
        "proc rgbToLab {{r 255} {g 255} {b 255}} {\n\
         \x20   foreach c [list $r $g $b] {\n\
         \x20       set cs [expr {$c / 255.0}]\n\
         \x20   }\n}\nrgbToLab 200 150 90\n",
    );
    let dispatch = scratch.write(
        "dispatch.tcl",
        "set cmd [lindex $argv 0]\nif {$cmd ne {}} {$cmd}\n",
    );
    let control = scratch.write(
        "control.tcl",
        "foreach x {1 2} {\n    set d [dict create k $x]\n    puts [llength $d]\n}\n",
    );
    let output = run_tcl_allow_failure(&[
        "diag",
        "--dialect",
        "tcl8.6",
        "--json",
        numeric.to_str().unwrap(),
        dispatch.to_str().unwrap(),
        control.to_str().unwrap(),
    ]);
    let shimmers: Vec<_> = diag_codes_by_file(&output)
        .into_iter()
        .filter(|(_, code)| code == "S101")
        .map(|(file, _)| file)
        .collect();
    assert_eq!(shimmers, [control.to_str().unwrap()]);
}

/// Write each `(name, text)` into one scratch directory, run `tcl diag` over
/// all of them in order, and return the combined report text.
fn multi_file_diag_text(tag: &str, files: &[(&str, &str)]) -> String {
    let scratch = Scratch::new(&format!("multi-{tag}"));
    let mut args: Vec<String> = vec!["diag".to_owned()];
    for (name, text) in files {
        let path = scratch.write(name, text);
        args.push(path.to_str().expect("utf-8 path").to_owned());
    }
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    String::from_utf8(run_tcl_allow_failure(&borrowed)).expect("utf-8 output")
}

/// Run `tcl diag --json` over one `.tcl` document written to a scratch file and
/// return every row as a `(code, line)` pair in report order.
fn tcl_diag_rows(tag: &str, text: &str) -> Vec<(String, u64)> {
    let scratch = Scratch::new(&format!("cr-{tag}"));
    let path = scratch.write("doc.tcl", text);

    let out = run_tcl_allow_failure(&["diag", path.to_str().expect("utf-8 path"), "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&out).expect("diag JSON");
    report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .map(|d| {
            (
                d["code"].as_str().expect("code").to_owned(),
                d["line"].as_u64().expect("line"),
            )
        })
        .collect()
}

#[test]
fn diag_resolves_tcloo_instance_commands_through_namespace_path() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path",
        "oo::class create K {method alpha {} {return hit}}\n\
         namespace eval shim {}\n\
         proc uncalled {} {K create ::shim::unmade}\n\
         if {0} {K create ::shim::skipped}\n\
         K create ::shim::obj\n\
         namespace eval app {\n\
             namespace path ::shim\n\
             obj alpha\n\
             ::shim::obj alpha\n\
             catch {unmade alpha}\n\
             catch {skipped alpha}\n\
             namespace path {}\n\
             obj alpha\n\
         }\n",
    );
    let unknown_lines: Vec<_> = rows
        .iter()
        .filter_map(|(code, line)| (code == "W123").then_some(*line))
        .collect();
    assert_eq!(unknown_lines, [10, 11, 13], "{rows:?}");
}

#[test]
fn diag_resolves_tcloo_path_receivers_only_while_established() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path-lifetime",
        "oo::class create K {method alpha {} {return hit}}\n\
         namespace eval shim {}\n\
         namespace eval app {\n\
             namespace path ::shim\n\
             catch {obj alpha}\n\
             K create ::shim::obj\n\
             obj alpha\n\
             rename ::shim::obj ::shim::moved\n\
             catch {obj alpha}\n\
             moved alpha\n\
             K create ::shim::obj\n\
             obj alpha\n\
         }\n",
    );
    let unknown_lines: Vec<_> = rows
        .iter()
        .filter_map(|(code, line)| (code == "W123").then_some(*line))
        .collect();
    assert_eq!(unknown_lines, [5, 9], "{rows:?}");
}

#[test]
fn diag_path_does_not_revive_destroyed_or_failed_tcloo_instances() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path-destruction",
        "oo::class create K {method alpha {} {return hit}}\n\
         oo::class create R {method alpha {} {return hit}}\n\
         oo::class create F {constructor {} {error abort}}\n\
         namespace eval shim {}\n\
         K create ::shim::deleted\n\
         R create ::shim::kept\n\
         rename K {}\n\
         rename R Renamed\n\
         proc R args {}\n\
         rename R {}\n\
         catch {F create ::shim::failed}\n\
         namespace eval app {\n\
             namespace path ::shim\n\
             catch {deleted alpha}\n\
             catch {failed alpha}\n\
             kept alpha\n\
         }\n",
    );
    let unknown_lines: Vec<_> = rows
        .iter()
        .filter_map(|(code, line)| (code == "W123").then_some(*line))
        .collect();
    assert_eq!(unknown_lines, [14, 15], "{rows:?}");
}

#[test]
fn diag_tcloo_path_keeps_class_retirements_at_the_call_site() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path-class-retirements",
        "oo::class create Base {method alpha {} {return hit}}\n\
         oo::class create Kid {superclass Base}\n\
         oo::class create K {method alpha {} {return hit}}\n\
         namespace eval shim {}\n\
         Kid create ::shim::child\n\
         K create ::shim::original\n\
         rename K {}\n\
         rename Base {}\n\
         namespace eval app {\n\
             namespace path ::shim\n\
             catch {original alpha}\n\
             catch {child alpha}\n\
         }\n\
         proc K args {}\n\
         rename K {}\n",
    );
    let unknown_lines: Vec<_> = rows
        .iter()
        .filter_map(|(code, line)| (code == "W123").then_some(*line))
        .collect();
    assert_eq!(unknown_lines, [11, 12], "{rows:?}");
}

#[test]
fn diag_tcloo_path_observes_class_replacement_by_a_procedure() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path-class-replacement",
        "oo::class create K {method alpha {} {return hit}}\n\
         oo::class create M {method alpha {} {return moved}}\n\
         oo::class create A {method alpha {} {return alias}}\n\
         namespace eval shim {}\n\
         K create ::shim::original\n\
         rename M Current\n\
         Current create ::shim::relocated\n\
         A create ::shim::aliased\n\
         proc uncalled {} {proc ::K args {}}\n\
         if {0} {proc K args {}}\n\
         catch {proc K {{a b c}} {}}\n\
         catch {proc K {} [error stop]}\n\
         catch {proc K {*}{ } {}}\n\
         catch {interp alias {} ::K {*}{ } list}\n\
         catch {set unused [proc K {*}{ } {}]}\n\
         set unused [expr {0 && [proc K args {}]}]\n\
         namespace eval app {\n\
             namespace path ::shim\n\
             puts [original alpha]\n\
             proc ::K args {}\n\
             puts [catch {original alpha} message]; puts $message\n\
             proc ::M args {}\n\
             puts [relocated alpha]\n\
             proc ::Current args {}\n\
             rename ::Current ::Latest\n\
             puts [catch {relocated alpha} message]; puts $message\n\
             puts [aliased alpha]\n\
             interp alias {} ::A {} list\n\
             puts [catch {aliased alpha} message]; puts $message\n\
         }\n",
    );
    let unknown_lines: Vec<_> = rows
        .iter()
        .filter_map(|(code, line)| (code == "W123").then_some(*line))
        .collect();
    assert_eq!(unknown_lines, [21, 26, 29], "{rows:?}");
}

#[test]
fn diag_resolves_a_tcloo_path_receiver_after_a_local_shadow_moves() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path-shadow",
        "oo::class create K {method alpha {} {return hit}}\n\
         namespace eval shim {}\n\
         namespace eval app {\n\
             proc obj {args} {return local}\n\
             namespace path ::shim\n\
         }\n\
         K create ::shim::obj\n\
         rename ::app::obj ::app::moved\n\
         namespace eval app {obj alpha}\n",
    );
    assert!(!rows.iter().any(|(code, _)| code == "W123"), "{rows:?}");
}

#[test]
fn diag_path_does_not_revive_a_tcloo_instance_in_a_deleted_namespace() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path-deleted-namespace",
        "oo::class create K {method alpha {} {return hit}}\n\
         namespace eval shim {}\n\
         K create ::shim::obj\n\
         namespace eval app {\n\
             namespace path ::shim\n\
             obj alpha\n\
         }\n\
         namespace delete ::shim\n\
         namespace eval app {catch {obj alpha}}\n\
         namespace eval shim {}\n\
         K create ::shim::obj\n\
         namespace eval app {\n\
             catch {obj alpha}\n\
             namespace path ::shim\n\
             obj alpha\n\
         }\n",
    );
    let unknown_lines: Vec<_> = rows
        .iter()
        .filter_map(|(code, line)| (code == "W123").then_some(*line))
        .collect();
    assert_eq!(unknown_lines, [9, 13], "{rows:?}");
}

#[test]
fn diag_tcloo_path_observes_namespace_teardown_through_an_alias() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path-aliased-namespace",
        "oo::class create K {method alpha {} {return hit}}\n\
         namespace eval shim {}\n\
         K create ::shim::obj\n\
         namespace eval app {namespace path ::shim; obj alpha}\n\
         interp alias {} ns {} namespace\n\
         ns delete shim\n\
         namespace eval app {obj alpha}\n",
    );
    let unknown_lines: Vec<_> = rows
        .iter()
        .filter_map(|(code, line)| (code == "W123").then_some(*line))
        .collect();
    assert_eq!(unknown_lines, [7], "{rows:?}");
}

#[test]
fn diag_tcloo_path_observes_teardown_of_a_moved_class() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path-moved-class",
        "oo::class create K {method alpha {} {return hit}}\n\
         namespace eval makers {}\n\
         namespace eval shim {}\n\
         rename K ::makers::Moved\n\
         ::makers::Moved create ::shim::obj\n\
         namespace eval app {namespace path ::shim; obj alpha}\n\
         namespace delete ::makers\n\
         namespace eval app {obj alpha}\n",
    );
    let unknown_lines: Vec<_> = rows
        .iter()
        .filter_map(|(code, line)| (code == "W123").then_some(*line))
        .collect();
    assert_eq!(unknown_lines, [8], "{rows:?}");
}

#[test]
fn diag_tcloo_path_observes_retirement_after_a_class_name_is_reused() {
    let rows = tcl_diag_rows(
        "tcloo-instance-path-reused-class-name",
        "oo::class create K {method alpha {} {return hit}}\n\
         namespace eval shim {}\n\
         rename K Old\n\
         Old create ::shim::obj\n\
         oo::class create K {method alpha {} {return other}}\n\
         rename Old {}\n\
         namespace eval app {namespace path ::shim; obj alpha}\n",
    );
    let unknown_lines: Vec<_> = rows
        .iter()
        .filter_map(|(code, line)| (code == "W123").then_some(*line))
        .collect();
    assert_eq!(unknown_lines, [7], "{rows:?}");
}

#[test]
fn diag_tcloo_path_follows_the_release_during_active_namespace_teardown() {
    let scratch = Scratch::new("tcloo-active-namespace-teardown");
    scratch.write(
        "active.tcl",
        "oo::class create K {method alpha {} {return hit}}\n\
         namespace eval shim {\n\
             K create ::shim::obj\n\
             namespace eval ::app {\n\
                 namespace path ::shim\n\
                 namespace delete ::shim\n\
                 puts [obj alpha]\n\
             }\n\
         }\n\
         namespace eval app {obj alpha}\n",
    );
    for (dialect, expected) in [
        ("tcl8.6", &[7, 10][..]),
        ("tcl9.0", &[10][..]),
        ("tcl9.1", &[10][..]),
    ] {
        let rows = diag_rows_in_with(&scratch, &["--dialect", dialect], &["active.tcl"]);
        let unknown_lines: Vec<_> = rows
            .iter()
            .filter_map(|(_, code, line, _)| (code == "W123").then_some(*line))
            .collect();
        assert_eq!(unknown_lines, expected, "{dialect}: {rows:?}");
    }
}

/// `::tcl::dict::with` reads its dictionary as `dict with` does; only the
/// private-namespace hint tells the spellings apart (#2247).
#[test]
fn diag_dict_with_counts_its_dictionary_as_used() {
    for (head, private_call) in [("::tcl::dict::with", true), ("dict with", false)] {
        let source = format!(
            "proc show {{}} {{\n    set d {{a 1}}\n    {head} d {{puts $a}}\n}}\n\
             proc unused_control {{}} {{\n    set unused 1\n    return ok\n}}\n"
        );
        let rows = tcl_diag_rows("dict-with-unused", &source);
        let lines = |code: &str| {
            rows.iter()
                .filter_map(|(found, line)| (found == code).then_some(*line))
                .collect::<Vec<_>>()
        };
        assert_eq!(lines("W211"), [6], "{head}: {rows:?}");
        if private_call {
            assert_eq!(lines("W143"), [3], "{head}: {rows:?}");
        } else {
            assert!(lines("W143").is_empty(), "{head}: {rows:?}");
        }
    }
}

/// A dictionary body binds the keys its dictionary holds when it runs, after
/// any `dict unset` or `dict set` before it. Pinned Tcl 8.5–9.1 raise `can't
/// read` for each W210 case and run the others (#2246).
#[test]
fn diag_dict_body_binds_the_keys_its_dictionary_holds_when_it_runs() {
    let w210_lines = |source: &str| -> Vec<u64> {
        tcl_diag_rows("dict-body-keys", source)
            .into_iter()
            .filter_map(|(code, line)| (code == "W210").then_some(line))
            .collect()
    };
    let top_level = "set d {a 1}\ndict unset d a\ndict with d {puts $a}\n";
    assert_eq!(w210_lines(top_level), [3], "{top_level}");
    for (update, body, warns) in [
        ("dict unset d a", "dict with d {puts $a}", true),
        (
            "::tcl::dict::unset d a",
            "::tcl::dict::with d {puts $a}",
            true,
        ),
        ("dict unset d a", "dict update d a v {puts $v}", true),
        ("dict set d b 2", "dict with d {puts \"$a $b\"}", false),
        (
            "dict set d b 2",
            "::tcl::dict::update d b v {puts $v}",
            false,
        ),
    ] {
        let source =
            format!("proc p {{}} {{\n    set d {{a 1}}\n    {update}\n    {body}\n}}\np\n");
        let expected: &[u64] = if warns { &[4] } else { &[] };
        assert_eq!(w210_lines(&source), expected, "{source}");
    }
}

/// An `upvar` / `namespace upvar` otherVar names a cell another frame owns
/// (`ArgRole::VarCell`, #2259), so it is neither a local read (W210) nor a
/// local store (W211); `$v` in a computed one is the parameter's read. Only
/// the control's dead store fires.
#[test]
fn diag_upvar_other_vars_are_not_local_reads_or_stores() {
    let source = "namespace eval ::mypkg {\n    variable version 1\n}\n\
                  proc p {v} {\n    namespace upvar ::mypkg $v local\n    return $local\n}\n\
                  proc q {} {\n    upvar 1 other local\n    return $local\n}\n\
                  proc r {} {\n    namespace upvar ::mypkg version local\n    return $local\n}\n\
                  proc s {} {\n    upvar #0 ::mypkg::version a ::mypkg::missing b\n    \
                  return \"$a $b\"\n}\n\
                  proc unused_control {} {\n    set unused 1\n    return ok\n}\n";
    let rows = tcl_diag_rows("upvar-other-var", source);
    let lines = |code: &str| {
        rows.iter()
            .filter_map(|(found, line)| (found == code).then_some(*line))
            .collect::<Vec<_>>()
    };
    assert_eq!(lines("W211"), [21], "{rows:?}");
    assert!(lines("W210").is_empty(), "{rows:?}");
}

/// A `proc` whose namespace does not exist raises `unknown namespace`, so a
/// call after it still runs whatever the name meant before. Fed to tclsh 8.4.20
/// to 9.1.0 on standard input, which goes on after the error, the program
/// below prints `invalid command name "ip::version"`; `tcl opt` had folded
/// the call to `puts shadowed` (O103, #2424). With `namespace eval ip {}`
/// first, the fold is right and stays.
#[test]
fn opt_keeps_a_call_to_a_proc_whose_namespace_is_missing() {
    let source = "proc ip::version {a} {return shadowed}\nputs [ip::version 1.2.3.4]\n";
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        let out = String::from_utf8(run_tcl(&[
            "opt",
            "--profile",
            "full",
            "--dialect",
            dialect,
            "--source",
            source,
        ]))
        .expect("utf-8 output");
        assert!(
            out.contains("puts [ip::version 1.2.3.4]"),
            "{dialect}: {out}"
        );
        assert!(!out.contains("O103"), "{dialect}: {out}");
    }

    let source = format!("namespace eval ip {{}}\n{source}");
    let out = String::from_utf8(run_tcl(&[
        "opt",
        "--profile",
        "full",
        "--dialect",
        "tcl8.6",
        "--source",
        &source,
    ]))
    .expect("utf-8 output");
    assert!(out.contains("puts shadowed"), "{out}");
}

/// A core ensemble's `::tcl::<ensemble>` namespace exists from the release
/// that creates it, so a procedure defined there needs no `namespace eval` and
/// a call to it folds. Where the release lacks the namespace, tclsh raises
/// `unknown namespace` at the `proc` and the call is kept: pinned 8.5 has
/// `::tcl::string` but not `::tcl::array`, and 8.4 has neither (#2423,
/// #2424).
#[test]
fn opt_folds_a_proc_in_a_core_ensemble_namespace_only_where_it_exists() {
    for (dialect, namespace, folds) in [
        ("tcl8.6", "string", true),
        ("tcl8.6", "array", true),
        ("tcl8.5", "string", true),
        ("tcl8.5", "array", false),
        ("tcl8.4", "string", false),
    ] {
        let source = format!(
            "proc ::tcl::{namespace}::helper {{}} {{return 7}}\nputs [::tcl::{namespace}::helper]\n"
        );
        let out = String::from_utf8(run_tcl(&[
            "opt",
            "--profile",
            "full",
            "--dialect",
            dialect,
            "--source",
            &source,
        ]))
        .expect("utf-8 output");
        let kept = format!("puts [::tcl::{namespace}::helper]");
        if folds {
            assert!(out.contains("puts 7\n"), "{dialect} {namespace}: {out}");
        } else {
            assert!(out.contains(&kept), "{dialect} {namespace}: {out}");
        }
    }
}

/// The store a `dict with` or `dict update` reads stays live however the
/// invocation is spelled. Pinned Tcl 8.5–9.1 run every form; deleting the
/// store made the optimised script fail with `can't read "d"` (#2247).
#[test]
fn opt_keeps_the_dictionary_a_dict_with_reads() {
    for invocation in [
        "::tcl::dict::with d {puts $a}",
        "dict with d {puts $a}",
        "dict with \"d\" {puts $a}",
        "dict \"with\" d {puts $a}",
        "::tcl::dict::with \\d {puts $a}",
        "dict with d {*}$path {puts $a}",
        "::tcl::dict::update d a v {incr v}",
        "dict update d a v {incr v}",
    ] {
        let source = format!(
            "proc show {{path}} {{\n    set d {{a 1}}\n    {invocation}\n    return $d\n}}\nputs [show {{}}]\n"
        );
        let out = String::from_utf8(run_tcl(&[
            "opt",
            "--dialect",
            "tcl8.6",
            "--source",
            &source,
        ]))
        .expect("utf-8 output");
        assert!(out.contains("set d {a 1}"), "{invocation}: {out}");
    }
}

/// A `proc` that replaces an ensemble's implementation command replaces the
/// subcommand, so the call stays. tclsh 8.5.19, 8.6.18, 9.0.5 and 9.1.0
/// print `7` for each program below (and `3` for the alias); O129 had
/// folded every call to the builtin's answer (#2423). A command the
/// ensemble does not map leaves the fold in place: each of them prints `1`.
#[test]
fn opt_keeps_a_call_whose_ensemble_implementation_was_replaced() {
    for (definition, call) in [
        ("proc ::tcl::dict::size {d} {return 7}", "dict size {a 1}"),
        (
            "namespace eval ::tcl::dict {proc size {d} {return 7}}",
            "dict size {a 1}",
        ),
        (
            "rename ::tcl::dict::size ::tcl::dict::orig\nproc ::tcl::dict::size {d} {return 7}",
            "dict size {a 1}",
        ),
        (
            "interp alias {} ::tcl::dict::size {} string length",
            "dict size {a 1}",
        ),
        (
            "proc ::tcl::string::length {s} {return 7}",
            "string length abc",
        ),
    ] {
        let source = format!("{definition}\nputs [{call}]\n");
        let out = String::from_utf8(run_tcl(&[
            "opt",
            "--dialect",
            "tcl8.6",
            "--source",
            &source,
        ]))
        .expect("utf-8 output");
        assert!(
            out.contains(&format!("puts [{call}]")),
            "{definition}: {out}"
        );
    }

    let source = "proc ::tcl::dict::mycustom {d} {return 7}\nputs [dict size {a 1}]\n";
    let out = String::from_utf8(run_tcl(&["opt", "--dialect", "tcl8.6", "--source", source]))
        .expect("utf-8 output");
    assert!(out.contains("puts 1\n"), "{out}");
}

/// A nested core ensemble's implementation command is the outer ensemble's
/// too: tclsh 8.6 to 9.1 run a `proc ::tcl::binary::encode::base64` for
/// `binary encode base64`, so a procedure that calls it is no longer pure and
/// `puts [f]` must not fold to `puts ok` (#2423).
#[test]
fn opt_keeps_a_proc_whose_nested_ensemble_implementation_was_replaced() {
    let fold = |definition: &str, call: &str| {
        let source = format!("{definition}\nproc f {{}} {{{call}; return ok}}\nputs [f]\n");
        String::from_utf8(run_tcl(&[
            "opt",
            "--dialect",
            "tcl8.6",
            "--source",
            &source,
        ]))
        .expect("utf-8 output")
    };
    for (definition, call) in [
        (
            "proc ::tcl::binary::encode::base64 {s} {puts HIJACK; return H}",
            "binary encode base64 abc",
        ),
        (
            "namespace eval ::tcl::binary::encode {proc base64 {s} {puts HIJACK; return H}}",
            "binary encode base64 abc",
        ),
        (
            "proc ::tcl::binary::decode::hex {s} {puts HIJACK; return H}",
            "binary decode hex 616263",
        ),
    ] {
        let out = fold(definition, call);
        assert!(out.contains("puts [f]\n"), "{definition}: {out}");
    }

    let out = fold(
        "proc ::tcl::binary::encode::mycustom {s} {puts HIJACK; return H}",
        "binary encode base64 abc",
    );
    assert!(out.contains("puts ok\n"), "{out}");
}

/// #3014: `binary encode` came with Tcl 8.6, so before it a procedure that calls
/// it raises and has no constant result.
#[test]
fn opt_keeps_a_proc_that_calls_a_subcommand_its_release_lacks() {
    let source = "proc f {} {binary encode base64 abc; return ok}\nputs [f]\n";
    for (dialect, call) in [
        ("tcl8.4", "puts [f]\n"),
        ("tcl8.5", "puts [f]\n"),
        ("tcl8.6", "puts ok\n"),
        ("tcl9.1", "puts ok\n"),
    ] {
        let out = String::from_utf8(run_tcl(&["opt", "--dialect", dialect, "--source", source]))
            .expect("utf-8 output");
        assert!(out.contains(call), "{dialect}: {out}");
    }
}

/// Run `tcl diag --json` over one `.sslictcl` document written to a scratch
/// file (so the dialect routes by extension, not by content signature), and
/// return its `SSLIC*` rows as `(code, line)` pairs in report order.
fn sslictcl_diag_rows(tag: &str, text: &str) -> Vec<(String, u64)> {
    let scratch = Scratch::new(&format!("sslictcl-{tag}"));
    let path = scratch.write("doc.sslictcl", text);

    let out = run_tcl_allow_failure(&["diag", path.to_str().expect("utf-8 path"), "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&out).expect("diag JSON");
    report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter_map(|d| {
            let code = d["code"].as_str()?;
            code.starts_with("SSLIC")
                .then(|| (code.to_owned(), d["line"].as_u64().expect("line")))
        })
        .collect()
}

/// Write `text` to a scratch `doc.tcl` and run `tcl` with `args` against it
/// (the path is appended last), returning stdout. Mirrors the scratch-file
/// shape [`tcl_diag_rows`] uses, for verbs other than `diag`.
fn run_tcl_on_scratch_doc(tag: &str, text: &str, args: &[&str]) -> Vec<u8> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tcl-cli-cr-{tag}-{nanos}"));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let path = dir.join("doc.tcl");
    std::fs::write(&path, text).expect("write document");

    let mut full: Vec<&str> = args.to_vec();
    let path_str = path.to_str().expect("utf-8 path").to_owned();
    full.push(&path_str);
    let out = run_tcl_allow_failure(&full);
    std::fs::remove_dir_all(&dir).ok();
    out
}

/// `tcl find-legacy` (`rust/tcl-cli/src/commands/misc.rs`) must analyse the
/// normalised form of a lone-CR document (#1953): raw, the whole document
/// mis-parses as one command, so a legacy pattern past the first line is
/// either missed entirely or reported at the wrong line.
#[test]
fn find_legacy_reads_a_cr_terminated_tcl_document_the_way_the_editor_does() {
    let lf = "set x 1\nset y [expr $x+1]\nputs $y\n";
    let cr = lf.replace('\n', "\r");

    let lf_out = run_tcl_on_scratch_doc("legacy-lf", lf, &["find-legacy", "--json"]);
    let cr_out = run_tcl_on_scratch_doc("legacy-cr", &cr, &["find-legacy", "--json"]);
    let lf_json: serde_json::Value = serde_json::from_slice(&lf_out).expect("find-legacy JSON");
    let cr_json: serde_json::Value = serde_json::from_slice(&cr_out).expect("find-legacy JSON");

    assert_eq!(
        lf_json["issues"][0]["code"], "W100",
        "the `\\n` form is the reference reading: {lf_json}"
    );
    assert_eq!(
        lf_json["issues"][0]["line"], 2,
        "the unbraced expr sits on line 2: {lf_json}"
    );
    assert_eq!(
        cr_json, lf_json,
        "a lone-CR document must report the same legacy pattern at the same line as its `\\n` twin"
    );
}

/// `tcl minimize` (`rust/tcl-cli/src/commands/minimize.rs`) must reduce the
/// normalised form of a lone-CR document (#1953): raw, the document mis-parses
/// as one command, so the target diagnostic never fires and reduction fails
/// outright rather than reproducing a wrong minimal snippet.
#[test]
fn minimize_reduces_a_cr_terminated_document_the_way_the_editor_does() {
    let lf = "set a 1\nset b 2\nputs $a\n";
    let cr = lf.replace('\n', "\r");

    // `tcl minimize FILE CODE [--json]`: CODE is the final positional
    // argument (`InputArgs::inputs.split_last()`), so the scratch path must
    // come *before* it — `run_tcl_on_scratch_doc` appends its path last and
    // would leave CODE looking like a second input file.
    let minimize = |tag: &str, text: &str| -> Vec<u8> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tcl-cli-minimize-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let path = dir.join("doc.tcl");
        std::fs::write(&path, text).expect("write document");
        let out = run_tcl_allow_failure(&[
            "minimize",
            path.to_str().expect("utf-8 path"),
            "W211",
            "--json",
        ]);
        std::fs::remove_dir_all(&dir).ok();
        out
    };
    let lf_out = minimize("lf", lf);
    let cr_out = minimize("cr", &cr);
    let lf_json: serde_json::Value = serde_json::from_slice(&lf_out)
        .unwrap_or_else(|e| panic!("minimize JSON: {e}\n{lf_out:?}"));
    let cr_json: serde_json::Value = serde_json::from_slice(&cr_out)
        .unwrap_or_else(|e| panic!("minimize JSON: {e}\n{cr_out:?}"));

    assert_eq!(
        lf_json[0]["reproduces"], true,
        "the `\\n` form is the reference reading: {lf_json}"
    );
    assert_eq!(
        lf_json[0]["source"], "set a 2\n",
        "W211 minimises to the unused-set alone: {lf_json}"
    );
    assert_eq!(
        cr_json[0]["source"], lf_json[0]["source"],
        "a lone-CR document must minimise to the same reproducer as its `\\n` twin: {cr_json}"
    );
    assert_eq!(cr_json[0]["reproduces"], true);
}

/// `tcl callgraph` (`rust/tcl-cli/src/commands/graphs.rs`, shared by
/// `symbols` / `symbolgraph` / `dataflow` through the same `combine_sources`
/// call) must analyse the normalised form of a lone-CR document (#1953): raw,
/// both `proc` definitions collapse into one mis-parsed command and the whole
/// call graph comes back empty.
#[test]
fn callgraph_reads_a_cr_terminated_tcl_document_the_way_the_editor_does() {
    let lf = "proc foo {} {\n    bar\n}\nproc bar {} {\n    puts hi\n}\nfoo\n";
    let cr = lf.replace('\n', "\r");

    let lf_out = run_tcl_on_scratch_doc("cg-lf", lf, &["callgraph", "--json"]);
    let cr_out = run_tcl_on_scratch_doc("cg-cr", &cr, &["callgraph", "--json"]);
    let lf_json: serde_json::Value = serde_json::from_slice(&lf_out).expect("callgraph JSON");
    let cr_json: serde_json::Value = serde_json::from_slice(&cr_out).expect("callgraph JSON");

    assert_eq!(
        lf_json["nodes"].as_array().expect("nodes").len(),
        2,
        "the `\\n` form is the reference reading: {lf_json}"
    );
    // Neither side names its input file, so the two payloads must agree
    // byte-for-byte once both are read as the analyser reads them.
    assert_eq!(
        cr_json, lf_json,
        "a lone-CR document's call graph must match its `\\n` twin: {cr_json}"
    );
}

/// `tcl diff` (`rust/tcl-cli/src/commands/diff.rs`) must combine and analyse
/// the normalised form of each side (#1953): raw, a lone-CR side mis-parses as
/// one command while its `\n` twin parses as three, so the AST/IR/CFG layers
/// report a structural difference between two documents that are the same
/// script under a different line ending.
#[test]
fn diff_treats_a_lone_cr_document_as_identical_to_its_lf_twin() {
    let lf = "set a 1\nset b 2\nputs $a\n";
    let cr = lf.replace('\n', "\r");

    let out = run_tcl_allow_failure(&[
        "diff",
        "--left-source",
        lf,
        "--right-source",
        &cr,
        "--show",
        "all",
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_slice(&out).expect("diff JSON");

    assert_eq!(
        report["equal"], true,
        "a lone-CR document and its `\\n` twin carry the same script, so every \
         layer must report equal rather than a spurious structural diff: {report}"
    );
    for layer in ["ast", "ir", "cfg"] {
        assert_eq!(
            report["layers"][layer]["equal"], true,
            "layer `{layer}` must not diverge on line-ending alone: {report}"
        );
    }
}

/// `tcl pkg discover` (`rust/tcl-cli/src/commands/pkg_discover.rs`) must scan
/// the normalised form of a lone-CR document (#1953): raw, the whole document
/// mis-parses as one command, so every `package require` after the first line
/// is invisible to discovery.
#[test]
fn pkg_discover_reads_a_cr_terminated_tcl_document_the_way_the_editor_does() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tcl-cli-pkg-discover-cr-{nanos}"));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    std::fs::write(
        dir.join("tclpkg.tcl"),
        "package demo-app\nversion 0.1.0\ntcl >=8.6\n",
    )
    .expect("write manifest");

    let lf = "set x 1\nputs $x\npackage require json 1.0\nputs done\npackage require http 2.9\n";
    let cr = lf.replace('\n', "\r");
    std::fs::write(dir.join("lf.tcl"), lf).expect("write lf source");
    std::fs::write(dir.join("cr.tcl"), &cr).expect("write cr source");

    let discover = |source: &str| -> Vec<(String, u64)> {
        let manifest = dir.join("tclpkg.tcl");
        let out = run_tcl_allow_failure(&[
            "pkg",
            "discover",
            dir.join(source).to_str().expect("utf-8 path"),
            "--manifest",
            manifest.to_str().expect("utf-8 path"),
            "--json",
        ]);
        let report: serde_json::Value = serde_json::from_slice(&out)
            .unwrap_or_else(|e| panic!("pkg discover JSON: {e}\n{out:?}"));
        report["requirements"]
            .as_array()
            .expect("requirements array")
            .iter()
            .map(|r| {
                (
                    r["name"].as_str().expect("name").to_owned(),
                    r["line"].as_u64().expect("line"),
                )
            })
            .collect()
    };

    let lf_requirements = discover("lf.tcl");
    let cr_requirements = discover("cr.tcl");
    std::fs::remove_dir_all(&dir).ok();

    assert_eq!(
        lf_requirements,
        vec![("json".to_owned(), 3), ("http".to_owned(), 5)],
        "the `\\n` form is the reference reading"
    );
    assert_eq!(
        cr_requirements, lf_requirements,
        "a lone-CR document must discover the same requirements at the same lines \
         as its `\\n` twin: {cr_requirements:?}"
    );
}

/// `tcl compwasm` (`rust/tcl-cli/src/commands/compile.rs`) must build the
/// `CompilationUnit` from the normalised form of a lone-CR document (#1953):
/// raw, the document mis-parses as one command, so the compiled module never
/// defines the `proc` at all — a mis-parse is not just a wrong report here,
/// it is wrong emitted code.
#[test]
fn compwasm_compiles_a_cr_terminated_document_the_way_the_editor_does() {
    let lf = "proc foo {} {\n    return 1\n}\nputs [foo]\n";
    let cr = lf.replace('\n', "\r");

    let wat_for = |tag: &str, text: &str| -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tcl-cli-compwasm-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let src_path = dir.join("doc.tcl");
        std::fs::write(&src_path, text).expect("write document");
        let wasm_path = dir.join("out.wasm");
        let wat_path = dir.join("out.wat");
        let output = tcl()
            .args([
                "compwasm",
                src_path.to_str().expect("utf-8 path"),
                "-o",
                wasm_path.to_str().expect("utf-8 path"),
                "--wat-output",
                wat_path.to_str().expect("utf-8 path"),
            ])
            .output()
            .expect("failed to spawn tcl binary");
        assert!(
            output.status.success(),
            "tcl compwasm exited {:?}\nstderr: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        );
        let wat = std::fs::read_to_string(&wat_path).expect("read WAT output");
        std::fs::remove_dir_all(&dir).ok();
        wat
    };

    let lf_wat = wat_for("lf", lf);
    let cr_wat = wat_for("cr", &cr);

    assert!(
        lf_wat.contains("$::foo"),
        "the `\\n` form is the reference reading and must compile `foo` as a \
         function: {lf_wat}"
    );
    assert_eq!(
        cr_wat, lf_wat,
        "a lone-CR document must compile to the same module as its `\\n` twin"
    );
}

/// The committed `samples/optimiser/` outputs are what the current optimiser
/// produces, byte for byte.
///
/// Without a test comparing them to a real run, committed samples can drift
/// from actual behaviour undetected — e.g. showing an `incr` rewrite the
/// current optimiser declines, or a footer format it no longer emits. The
/// regeneration loop in `samples/optimiser/README.md` is exactly this test,
/// so a pass that changes what any profile emits fails here until the
/// samples are refreshed with it.
#[test]
fn samples_optimiser_profiles_are_regenerated() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let input = root.join("samples/optimiser/input.tcl");
    let input = input.to_str().expect("the sample path is UTF-8");
    for profile in ["readability", "standard", "full", "aggressive"] {
        let produced = String::from_utf8(run_tcl(&["opt", "--profile", profile, input]))
            .expect("tcl opt emits UTF-8");
        let committed_path = root.join(format!("samples/optimiser/profile_{profile}.tcl"));
        let committed = std::fs::read_to_string(&committed_path)
            .unwrap_or_else(|e| panic!("reading {}: {e}", committed_path.display()));
        assert_eq!(
            produced, committed,
            "samples/optimiser/profile_{profile}.tcl no longer matches the optimiser. \
             Regenerate the four outputs with the loop in samples/optimiser/README.md, \
             and check the per-profile prose there still describes what they show.",
        );
    }
}

/// A scratch directory for one test, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tcl-cli-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        Self(dir)
    }

    /// Write `text` at `rel` (directories created) and return its path.
    fn write(&self, rel: &str, text: &str) -> PathBuf {
        self.write_bytes(rel, text.as_bytes())
    }

    /// Write `bytes` at `rel` (directories created) and return its path.
    fn write_bytes(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("parent dir");
        std::fs::write(&path, bytes).expect("write file");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A `tcl` that `cargo test` spawns keeps its compiled packs out of the
/// developer's cache: cargo's `[env]` names a cache directory in the checkout
/// (#2547). Without it, one `tcl diag` of a one-line file wrote 7.2 MB of
/// compiled packs under `$XDG_CACHE_HOME/tcl-lsp/spectcl`.
#[test]
fn a_spawned_tcl_keeps_its_pack_cache_out_of_the_user_cache() {
    let scratch = Scratch::new("user-cache");
    let source = scratch.write("a.tcl", "puts hi\n");
    let user_cache = scratch.0.join("cache");
    let output = tcl()
        .env("XDG_CACHE_HOME", &user_cache)
        .args(["diag", source.to_str().expect("utf-8 path")])
        .output()
        .expect("failed to spawn tcl binary");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let packs = user_cache.join("tcl-lsp").join("spectcl");
    assert!(!packs.exists(), "wrote {}", packs.display());
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn index_overview_and_inspection_show_one_saved_database_at_a_time() {
    use std::collections::BTreeMap;
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::workspace_index::DiskIndexSeed;
    use tcl_lsp_core::workspace_index::persistence::{EncodeEntry, Entry, IndexCache, digest};

    let scratch = Scratch::new("index-inspection");
    let build = scratch.0.join(format!("test-{:032x}", 1));
    let path = build.join(format!("lib/demo-{:032x}.redb", 1));
    let other = build.join(format!("ws/other-{:032x}.redb", 2));
    let producer = serde_json::json!({"source": {
        "kind": "library", "directory": "/libraries/demo",
        "packages": [{"name": "Demo", "version": "1.2"}],
    }});
    let (cache, _) = IndexCache::open_recovering_with_producer(&path, Some(&producer)).unwrap();
    let source = "proc example {} {}";
    let mut analyser = Analyser::new();
    let analysis = analyser.analyse(source, "tcl8.6");
    let uri = "file:///libraries/demo/library.tcl";
    let seed = DiskIndexSeed::from_shared_analysis(uri, &analysis);
    let entry =
        |seed| Entry::encode(seed, source, digest(source.as_bytes()), 1, Vec::new()).unwrap();
    assert!(
        cache
            .write_scan(
                &BTreeMap::from([(uri.to_owned(), entry(&seed))]),
                None,
                false,
                Some((1, r#"{"dialect":"tcl8.6"}"#)),
                || true,
            )
            .unwrap()
    );
    drop(cache);
    let sibling = IndexCache::open(&other).unwrap();
    let other_uri = "file:///other/sibling.tcl";
    let other_seed = DiskIndexSeed::from_shared_analysis(other_uri, &analysis);
    sibling
        .write(
            &BTreeMap::from([(other_uri.to_owned(), entry(&other_seed))]),
            None,
        )
        .unwrap();
    drop(sibling);

    let env = [("TCL_LSP_INDEX_CACHE_DIR", scratch.0.as_os_str())];
    let run = |args: &[&str]| String::from_utf8(run_tcl_env(args, &env)).unwrap();
    let overview = run(&["index"]);
    assert!(overview.contains("Package Demo 1.2"), "{overview}");
    assert!(overview.contains("1 file, 0 artifacts"), "{overview}");
    assert!(
        overview.contains(other.file_name().unwrap().to_str().unwrap()),
        "{overview}"
    );
    let path = path.to_str().unwrap();
    assert_eq!(run(&["index", "--database", path, "files"]).trim(), uri);
    let explanation = run(&["index", "explain", "library.tcl", "--database", path]);
    let explanation: serde_json::Value = serde_json::from_str(&explanation).unwrap();
    assert_eq!(explanation["analysisContext"]["dialect"], "tcl8.6");
    let definitions = run(&["index", "--database", path, "show", "::example"]);
    assert!(definitions.contains(uri), "{definitions}");
    let contexts = run(&["index", "--database", path, "dump", "--table", "contexts"]);
    let contexts: serde_json::Value = serde_json::from_str(&contexts).unwrap();
    assert_eq!(contexts["inputs"]["dialect"], "tcl8.6");

    let rejected = tcl()
        .envs(env)
        .args(["index", "--database", path, "--drop"])
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert_eq!(run(&["index", "--database", path, "files"]).trim(), uri);
}

/// Run the built `tcl` binary with `args` and `env`, tolerating a non-zero
/// exit, and return its stdout. `env` applies over [`tcl`]'s isolation, so
/// an `XDG_CONFIG_HOME` there names the global layer the run reads.
fn run_tcl_env(args: &[&str], env: &[(&str, &std::ffi::OsStr)]) -> Vec<u8> {
    let mut command = tcl();
    command.args(args);
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("failed to spawn tcl binary").stdout
}

/// `(file label, code)` pairs of a `diag --json` report.
fn diag_codes_by_file(out: &[u8]) -> Vec<(String, String)> {
    let report: serde_json::Value = serde_json::from_slice(out).expect("diag JSON");
    report
        .as_array()
        .expect("report array")
        .iter()
        .flat_map(|file| {
            let label = file["file"].as_str().expect("file").to_owned();
            file["diagnostics"]
                .as_array()
                .expect("diagnostics")
                .iter()
                .map(move |d| (label.clone(), d["code"].as_str().expect("code").to_owned()))
        })
        .collect()
}

/// Every `suppressed` row of a `diag --show-suppressed --json` report,
/// across all files — empty for a file with no `suppressed` key (the flag
/// was not given).
fn diag_suppressed_rows(out: &[u8]) -> Vec<serde_json::Value> {
    let report: serde_json::Value = serde_json::from_slice(out).expect("diag JSON");
    report
        .as_array()
        .expect("report array")
        .iter()
        .flat_map(|file| {
            file.get("suppressed")
                .and_then(serde_json::Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

/// A `while` whose counter the body never touches, against a bound the
/// solver cannot decide (a parameter, so no header fact settles it): W242,
/// the one code the catalogue declares default-off. Against a literal bound
/// the header is decided true at every test and the loop draws W241 instead.
const UNPROVABLE_LOOP: &str =
    "proc p {n} {\n    set i 0\n    while {$i < $n} {\n        puts $i\n    }\n}\n";

/// An abstaining document keeps the codes its bytes justify — the integrity
/// code and a bidirectional control, W305, which reads the decoded text as
/// text — as the editor's abstention does. A UTF-16
/// byte-order mark ahead of UTF-8 text is what abstains here; the tail
/// decodes losslessly, so the override it carries is still there to find.
#[test]
fn diag_keeps_a_bidi_control_on_an_abstaining_document() {
    let scratch = Scratch::new("abstain-bidi");
    let no_config = scratch.write("config/.keep", "");
    let xdg = no_config.parent().expect("config dir").as_os_str();
    let env: &[(&str, &std::ffi::OsStr)] = &[("XDG_CONFIG_HOME", xdg)];
    let bom_then = |text: &str| {
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend_from_slice(text.as_bytes());
        bytes
    };
    let with = scratch.write_bytes("with.tcl", &bom_then("# \u{202E}hidden\nputs hi\n"));
    let without = scratch.write_bytes("without.tcl", &bom_then("# hidden\nputs hi\n"));
    let codes = |path: &std::path::Path| -> Vec<String> {
        let path = path.to_str().expect("utf-8 path");
        diag_codes_by_file(&run_tcl_env(&["diag", "--json", path], env))
            .into_iter()
            .map(|(_, code)| code)
            .collect()
    };
    assert_eq!(
        codes(&with),
        ["W109", "W305"],
        "the integrity code and the bidi control survive abstention"
    );
    assert_eq!(
        codes(&without),
        ["W109"],
        "without the control the integrity code stands alone"
    );
}

/// The catalogue's default-off codes are off for `tcl diag` as they are in
/// the editor, and `--enable` turns one on — the seed is the lowest layer,
/// under every flag (`docs/design/compiler/diagnostic-policy.md`
/// § Configuration).
#[test]
fn diag_seeds_the_default_off_codes_like_the_editor() {
    let scratch = Scratch::new("default-off");
    let no_config = scratch.write("config/.keep", "");
    let xdg = no_config.parent().expect("config dir").as_os_str();
    let env: &[(&str, &std::ffi::OsStr)] = &[("XDG_CONFIG_HOME", xdg)];
    let off = diag_codes_by_file(&run_tcl_env(
        &["diag", "--json", "--source", UNPROVABLE_LOOP],
        env,
    ));
    assert!(
        !off.iter().any(|(_, code)| code == "W242"),
        "W242 is default-off and must not fire unasked: {off:?}"
    );
    let on = diag_codes_by_file(&run_tcl_env(
        &[
            "diag",
            "--json",
            "--enable",
            "W242",
            "--source",
            UNPROVABLE_LOOP,
        ],
        env,
    ));
    assert!(
        on.iter().any(|(_, code)| code == "W242"),
        "`--enable W242` must reach a default-off code: {on:?}"
    );
}

/// The project and global layers resolve per input file (issue #2063): a
/// file under a `.tcl-lsp.ini` that turns W112 off reports none while its
/// sibling from another directory still does. The global `config.ini` is the
/// lowest layer, the flags sit above it, and a project file sits above both.
/// A configuration file only turns codes off (`[diagnostics] disabled = …`),
/// so the flag's `--enable` is what turns a code the global file disabled
/// back on.
#[test]
fn diag_resolves_the_project_and_global_layers_per_input_file() {
    let scratch = Scratch::new("layers");
    let trailing = "set x 1   \nputs $x\n";
    scratch.write("quiet/.tcl-lsp.ini", "[diagnostics]\ndisabled = W112\n");
    let quiet = scratch.write("quiet/nested/a.tcl", trailing);
    let loud = scratch.write("loud/b.tcl", trailing);
    let config = scratch.write("xdg/tcl-lsp/config.ini", "[diagnostics]\ndisabled = W112\n");
    let xdg = config
        .parent()
        .and_then(|p| p.parent())
        .expect("xdg root")
        .as_os_str();
    let empty = scratch.write("empty-xdg/.keep", "");
    let no_global = empty.parent().expect("empty xdg").as_os_str();

    let per_file = diag_codes_by_file(&run_tcl_env(
        &[
            "diag",
            "--json",
            quiet.to_str().unwrap(),
            loud.to_str().unwrap(),
        ],
        &[("XDG_CONFIG_HOME", no_global)],
    ));
    let has = |rows: &[(String, String)], file: &PathBuf, code: &str| {
        rows.iter().any(|(label, c)| {
            label.ends_with(file.file_name().unwrap().to_str().unwrap()) && c == code
        })
    };
    assert!(
        !has(&per_file, &quiet, "W112"),
        "the project file above a.tcl turns W112 off: {per_file:?}"
    );
    assert!(
        has(&per_file, &loud, "W112"),
        "b.tcl sits under no project file and keeps W112: {per_file:?}"
    );

    // The global file reaches both.
    let with_global = diag_codes_by_file(&run_tcl_env(
        &[
            "diag",
            "--json",
            quiet.to_str().unwrap(),
            loud.to_str().unwrap(),
        ],
        &[("XDG_CONFIG_HOME", xdg)],
    ));
    assert!(
        !has(&with_global, &quiet, "W112"),
        "global and project both disable W112 for a.tcl: {with_global:?}"
    );
    assert!(
        !has(&with_global, &loud, "W112"),
        "the global file disables W112 for b.tcl: {with_global:?}"
    );

    // `--enable` overrules the global file, and the project file overrules
    // the flag.
    let enabled = diag_codes_by_file(&run_tcl_env(
        &[
            "diag",
            "--json",
            "--enable",
            "W112",
            quiet.to_str().unwrap(),
            loud.to_str().unwrap(),
        ],
        &[("XDG_CONFIG_HOME", xdg)],
    ));
    assert!(
        has(&enabled, &loud, "W112"),
        "`--enable W112` overrules the global `disabled = W112`: {enabled:?}"
    );
    assert!(
        !has(&enabled, &quiet, "W112"),
        "the project `disabled = W112` overrules `--enable`: {enabled:?}"
    );

    // An inline `--source` has no path, so no project layer: the global
    // file alone decides, and `--enable` in the invocation layer overrules it.
    let inline = diag_codes_by_file(&run_tcl_env(
        &["diag", "--json", "--source", trailing],
        &[("XDG_CONFIG_HOME", xdg)],
    ));
    assert!(
        !inline.iter().any(|(_, code)| code == "W112"),
        "the global layer reaches an inline source: {inline:?}"
    );
    let flagged = diag_codes_by_file(&run_tcl_env(
        &["diag", "--json", "--enable", "W112", "--source", trailing],
        &[("XDG_CONFIG_HOME", xdg)],
    ));
    assert!(
        flagged.iter().any(|(_, code)| code == "W112"),
        "`--enable` sits above the global file: {flagged:?}"
    );
}

/// A project file turns back on a code the global file turned off: an INI
/// layer's contribution is a per-code tri-state, spelled `CODE = true`
/// (`docs/design/contracts/xdg-config.md` § `[diagnostics]`), and the
/// project layer sits above the global one.
#[test]
fn diag_a_project_file_turns_a_code_back_on() {
    let scratch = Scratch::new("turn-back-on");
    let trailing = "set x 1   \nputs $x\n";
    scratch.write("project/.tcl-lsp.ini", "[diagnostics]\nW112 = true\n");
    let inside = scratch.write("project/inside.tcl", trailing);
    let outside = scratch.write("sibling/outside.tcl", trailing);
    let config = scratch.write("xdg/tcl-lsp/config.ini", "[diagnostics]\ndisabled = W112\n");
    let xdg = config
        .parent()
        .and_then(std::path::Path::parent)
        .expect("xdg root")
        .as_os_str();
    let rows = diag_codes_by_file(&run_tcl_env(
        &[
            "diag",
            "--json",
            inside.to_str().unwrap(),
            outside.to_str().unwrap(),
        ],
        &[("XDG_CONFIG_HOME", xdg)],
    ));
    let has = |file: &str, code: &str| {
        rows.iter()
            .any(|(label, c)| label.ends_with(file) && c == code)
    };
    assert!(
        has("inside.tcl", "W112"),
        "the project's `W112 = true` overrules the global disable: {rows:?}"
    );
    assert!(
        !has("outside.tcl", "W112"),
        "outside the project the global disable stands: {rows:?}"
    );
}

/// `--show-suppressed` lists every suppressed finding with its reason
/// (`docs/design/compiler/diagnostic-policy.md` § Adapters, CLI rows); the
/// plain report is unaffected — no `suppressed` key at all.
#[test]
fn diag_show_suppressed_lists_every_hidden_finding_with_its_reason() {
    let fixture = fixtures_dir().join("noqaSuppression.tcl");
    let path = fixture.to_str().unwrap();

    let plain: serde_json::Value =
        serde_json::from_slice(&run_tcl_allow_failure(&["diag", "--json", path]))
            .expect("diag JSON");
    for file in plain.as_array().expect("report array") {
        assert!(
            file.get("suppressed").is_none(),
            "without the flag the JSON carries no `suppressed` key: {file}"
        );
    }

    let rows = diag_suppressed_rows(&run_tcl_allow_failure(&[
        "diag",
        "--json",
        "--show-suppressed",
        path,
    ]));
    let find = |code: &str| {
        rows.iter()
            .find(|r| r["code"] == code)
            .unwrap_or_else(|| panic!("no suppressed {code} row: {rows:?}"))
    };
    let w210 = find("W210");
    assert_eq!(w210["reason"], "inline-directive", "{w210}");
    assert!(
        w210["message"]
            .as_str()
            .is_some_and(|m| m.contains("suppressedByCode")),
        "the W210 on the `suppressedByCode` line: {w210}"
    );
    let s100 = find("S100");
    assert_eq!(s100["reason"], "inline-directive", "{s100}");
    assert!(
        s100["message"]
            .as_str()
            .is_some_and(|m| m.contains("dictValue")),
        "the S100 on the `dictValue` line: {s100}"
    );
}

/// A code a layer disables is a declared gap when nothing computes a
/// finding for it — `--disable` occupies the invocation layer — and the
/// default-off seed (W242 here) is omitted: it is the catalogue's baseline,
/// identical for every file, and listing it on every file buries the answer.
#[test]
fn diag_show_suppressed_lists_a_disabled_analyser_code_as_a_gap() {
    let rows = diag_suppressed_rows(&run_tcl_allow_failure(&[
        "diag",
        "--disable",
        "W210",
        "--show-suppressed",
        "--json",
        "--source",
        "puts $y",
    ]));
    // The optimiser, which `diag` never runs, is one row on every document;
    // the rest is the one code the invocation turned off.
    let (not_run, rows): (Vec<&serde_json::Value>, Vec<&serde_json::Value>) =
        rows.iter().partition(|r| r.get("codes").is_some());
    assert_eq!(not_run.len(), 1, "{not_run:?}");
    assert_eq!(not_run[0]["producer"], "optimiser", "{not_run:?}");
    assert_eq!(not_run[0]["reason"], "optimiser-off", "{not_run:?}");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["line"], serde_json::Value::Null, "{rows:?}");
    assert_eq!(rows[0]["code"], "W210", "{rows:?}");
    assert_eq!(rows[0]["reason"], "disabled:invocation", "{rows:?}");
    assert!(
        !rows.iter().any(|r| r["code"] == "W242"),
        "the default-off seed is not listed as a gap: {rows:?}"
    );
}

/// The codes only the optimiser emits, which `tcl diag` declares as the one
/// producer it did not run: every catalogued optimisation code but those
/// the compiler checks and the O111 producer emit.
fn codes_only_the_optimiser_emits() -> Vec<String> {
    use tcl_compiler::compiler_checks::DiagCode;
    use tcl_lsp_core::diagnostic_policy::PRODUCED_WITHOUT_THE_OPTIMISER;
    DiagCode::ALL
        .iter()
        .filter(|code| code.is_optimisation() && !PRODUCED_WITHOUT_THE_OPTIMISER.contains(*code))
        .map(ToString::to_string)
        .collect()
}

/// The optimiser `diag` never runs is one `--show-suppressed` row per reason,
/// not one per code (`docs/design/compiler/diagnostic-policy.md` § Adapters):
/// the text row counts the codes, the JSON entry lists them, and a code the
/// compiler checks or the O111 producer emit is in neither, since those
/// producers ran.
#[test]
fn diag_show_suppressed_collapses_the_optimiser_into_one_row() {
    let only_the_optimisers = codes_only_the_optimiser_emits();
    let rows = diag_suppressed_rows(&run_tcl_allow_failure(&[
        "diag",
        "--show-suppressed",
        "--json",
        "--source",
        "set x 1   \nputs $y\n",
    ]));
    let not_run: Vec<&serde_json::Value> =
        rows.iter().filter(|r| r.get("codes").is_some()).collect();
    assert_eq!(not_run.len(), 1, "{rows:?}");
    let row = not_run[0];
    assert_eq!(row["producer"], "optimiser", "{row}");
    assert_eq!(row["reason"], "optimiser-off", "{row}");
    assert_eq!(row["message"], "optimiser not run on this surface", "{row}");
    assert_eq!(row["line"], serde_json::Value::Null, "{row}");
    assert!(row.get("code").is_none(), "{row}");
    assert_eq!(
        row["codes"],
        serde_json::json!(only_the_optimisers),
        "{row}"
    );
    for code in ["O100", "O105", "O106", "O111"] {
        assert!(
            !rows.iter().any(|r| r["code"] == code),
            "{code} is computed without the optimiser, so it is no gap: {rows:?}"
        );
    }

    let output = tcl()
        .args([
            "diag",
            "--show-suppressed",
            "--source",
            "set x 1   \nputs $y\n",
        ])
        .output()
        .expect("failed to spawn tcl binary");
    let rendered = String::from_utf8(output.stdout).expect("utf-8 output");
    let sentence = format!(
        "optimiser not run on this surface ({} codes) [optimiser-off]",
        only_the_optimisers.len()
    );
    assert_eq!(
        rendered
            .lines()
            .filter(|line| line.contains(&sentence))
            .count(),
        1,
        "{rendered}"
    );
    assert_eq!(
        rendered.matches("[optimiser-off]").count(),
        1,
        "no per-code optimiser row: {rendered}"
    );
}

/// An abstaining document declares what `tcl diag` did not run, as any
/// document does: the analyser's skip and the optimiser, each for the
/// reason the policy gives — the abstention, the step that fires first. A
/// UTF-16 byte-order mark ahead of UTF-8 text is what abstains here.
#[test]
fn diag_show_suppressed_declares_what_an_abstaining_document_did_not_run() {
    let scratch = Scratch::new("abstain-declared");
    let bom = scratch.write_bytes("bom.tcl", b"\xFF\xFEset x 1   \nputs $y\n");
    let path = bom.to_str().expect("utf-8 path");

    let output = tcl()
        .args(["diag", "--show-suppressed", "--json", path])
        .output()
        .expect("failed to spawn tcl binary");
    let codes: Vec<String> = diag_codes_by_file(&output.stdout)
        .into_iter()
        .map(|(_, code)| code)
        .collect();
    assert_eq!(codes, ["W109"], "the integrity code alone shows");
    let rows = diag_suppressed_rows(&output.stdout);
    let w242 = rows
        .iter()
        .find(|r| r["code"] == "W242")
        .unwrap_or_else(|| panic!("the analyser's declared skip: {rows:?}"));
    assert_eq!(w242["reason"], "encoding-abstention", "{w242}");
    let not_run: Vec<&serde_json::Value> =
        rows.iter().filter(|r| r.get("codes").is_some()).collect();
    assert_eq!(not_run.len(), 1, "{rows:?}");
    assert_eq!(not_run[0]["producer"], "optimiser", "{rows:?}");
    assert_eq!(not_run[0]["reason"], "encoding-abstention", "{rows:?}");
    assert_eq!(
        not_run[0]["codes"],
        serde_json::json!(codes_only_the_optimiser_emits()),
        "{rows:?}"
    );
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert!(
        stderr.contains(&format!("suppressed={} ", rows.len())),
        "{stderr}"
    );
}

/// O111 pairs with every W100 the analyser finds; `tcl diag` keeps
/// the optimiser off by policy, so O111 is an `OptimiserOff`
/// suppression here rather than a finding that silently never existed.
#[test]
fn diag_show_suppressed_lists_o111_as_optimiser_off() {
    let src = "set a 1\nset b [expr $a + 1]\n";
    let shown = diag_codes_by_file(&run_tcl_allow_failure(&["diag", "--json", "--source", src]));
    assert!(shown.iter().any(|(_, code)| code == "W100"), "{shown:?}");
    let hidden = diag_suppressed_rows(&run_tcl_allow_failure(&[
        "diag",
        "--show-suppressed",
        "--json",
        "--source",
        src,
    ]));
    let o111 = hidden
        .iter()
        .find(|r| r["code"] == "O111")
        .unwrap_or_else(|| panic!("no suppressed O111 row: {hidden:?}"));
    assert_eq!(o111["reason"], "optimiser-off", "{o111}");
}

/// The text form's `--show-suppressed` rows carry `[reason]`, and a file
/// whose only findings are suppressed still exits `0` — the exit status
/// counts shown problems only.
#[test]
fn diag_show_suppressed_text_rows_keep_the_exit_status() {
    let scratch = Scratch::new("show-suppressed-text");
    let only_suppressed = scratch.write("noqa.tcl", "# noqa: W210\nputs $y\n");
    let output = tcl()
        .args([
            "diag",
            "--show-suppressed",
            only_suppressed.to_str().unwrap(),
        ])
        .output()
        .expect("failed to spawn tcl binary");
    assert!(
        output.status.success(),
        "a document whose only finding is suppressed must exit 0: {output:?}"
    );
    let rendered = String::from_utf8(output.stdout).expect("utf-8 output");
    assert!(
        rendered.contains("hidden") && rendered.contains("[inline-directive]"),
        "{rendered}"
    );
}

/// #2062's own program: `tcl opt --profile full` keeps a dead store a
/// `# noqa: O109` marks, and eliminates it when the marker is gone.
#[test]
fn opt_keeps_a_store_a_noqa_o109_marks() {
    let scratch = Scratch::new("opt-o109");
    let marked = "proc f {} {\n    # noqa: O109\n    set x 1\n    set x 2\n    return $x\n}\n";
    let with = scratch.write("b.tcl", marked);
    let without = scratch.write("plain.tcl", &marked.replace("    # noqa: O109\n", ""));
    let opt = |path: &PathBuf| {
        String::from_utf8(run_tcl(&[
            "opt",
            path.to_str().expect("utf-8 path"),
            "--profile",
            "full",
        ]))
        .expect("utf-8 output")
    };
    let kept = opt(&with);
    assert_eq!(kept, marked, "no rewrite applies to the marked store");
    let removed = opt(&without);
    assert!(
        !removed.contains("set x 1"),
        "the unmarked store goes: {removed}"
    );
    assert!(removed.contains("O109"), "{removed}");
}

/// A dead or unused store that owns its line takes the whole line with it,
/// trailing blanks and CRLF included; one sharing its line with another
/// command or a comment leaves the rest of that line in place (issue #2216).
#[test]
fn opt_removes_the_whole_line_of_a_store_that_owns_it() {
    let scratch = Scratch::new("opt-dse-line");
    let source = concat!(
        "proc f {} {\n",
        "    set p \"again\"   \n",
        "    set p \"final\"\n",
        "    return $p\n",
        "}\n",
        "proc g {} {\n",
        "    set q 1\n",
        "    return 2\n",
        "}\n",
        "proc multiline {} {\n",
        "    set p [\n",
        "        expr {1 + 2}\n",
        "    ]\t \n",
        "    set p final\n",
        "    return $p\n",
        "}\n",
        "proc shared_line {} {\n",
        "    puts keep; set p again\n",
        "    set p final\n",
        "    return $p\n",
        "}\n",
        "proc with_comment {} {\n",
        "    set p again; # keep this comment\n",
        "    set p final\n",
        "    return $p\n",
        "}\n",
    );
    let opt = |name: &str, text: &str| {
        let path = scratch.write(name, text);
        String::from_utf8(run_tcl(&[
            "opt",
            path.to_str().expect("utf-8 path"),
            "--profile",
            "full",
        ]))
        .expect("utf-8 output")
    };
    let rendered = opt("dse.tcl", source);
    for kept in [
        "proc f {} {\n    set p \"final\"\n",
        "proc g {} {\n    return 2\n",
        "proc multiline {} {\n    set p final\n",
        "    puts keep; \n    set p final\n",
        "    ; # keep this comment\n    set p final\n",
    ] {
        assert!(rendered.contains(kept), "{kept:?} in {rendered:?}");
    }
    assert!(!rendered.contains("again"), "{rendered:?}");
    assert!(
        !rendered
            .lines()
            .any(|line| !line.is_empty() && line.trim().is_empty()),
        "no whitespace-only line survives: {rendered:?}"
    );
    let crlf = opt(
        "crlf.tcl",
        "proc h {} {\r\n    set q 1 \t\r\n    return 2\r\n}\r\n",
    );
    assert!(
        crlf.starts_with("proc h {} {\r\n    return 2\r\n}"),
        "{crlf:?}"
    );
}

/// `tcl opt` writes a tab in a value as a tab, not a run of spaces, when
/// stdout is not a terminal: tab expansion belongs to the highlighted
/// terminal rendering, never to the plain text a redirected or
/// `--no-colour` output carries (issue #2232).
#[test]
fn opt_writes_a_tab_as_a_tab_under_a_redirected_stdout() {
    let scratch = Scratch::new("opt-tab");
    let file = scratch.write("tab.tcl", "set r {a\tb}\nputs $r\n");
    let rendered =
        String::from_utf8(run_tcl(&["opt", file.to_str().expect("utf-8 path")])).unwrap();
    assert!(
        rendered.contains("a\tb"),
        "the tab in `r`'s value must survive a redirected `tcl opt`: {rendered:?}"
    );
}

/// `tcl highlight` writes the source's tabs verbatim when stdout is not a
/// terminal, under `--no-colour`, and as HTML; only the ANSI rendering
/// expands them, counting source columns rather than escape-code bytes
/// (issue #2241).
#[test]
fn highlight_writes_a_tab_as_a_tab_under_a_redirected_stdout() {
    let scratch = Scratch::new("highlight-tab");
    let source = "proc p {} {\n\tset r \"a\tb\"\n\treturn $r\n}\n";
    let file = scratch.write("tab.tcl", source);
    let path = file.to_str().expect("utf-8 path");

    let redirected = String::from_utf8(run_tcl(&["highlight", path])).unwrap();
    assert_eq!(
        redirected, source,
        "a redirected stdout carries the source verbatim"
    );

    let plain = String::from_utf8(run_tcl(&["highlight", "--no-colour", path])).unwrap();
    assert_eq!(plain, source, "`--no-colour` carries the source verbatim");

    let html = String::from_utf8(run_tcl(&["highlight", "--format", "html", path])).unwrap();
    assert!(html.contains("a\tb"), "HTML keeps the tab: {html:?}");

    let ansi = String::from_utf8(run_tcl(&["highlight", "--colour", path])).unwrap();
    assert!(
        !ansi.contains('\t'),
        "the ANSI rendering expands tabs: {ansi:?}"
    );
    assert!(
        ansi.contains("\"a    b\""),
        "the tab stop counts source columns, not escape codes: {ansi:?}"
    );

    // `a\<TAB>{b}` is one word in every Tcl from 8.4 to 9.1: expanding the
    // tab before lexing would split off a braced `{b}` word.
    let escaped = scratch.write("escaped.tcl", "set x a\\\t{b}\n");
    let ansi = String::from_utf8(run_tcl(&[
        "highlight",
        "--colour",
        escaped.to_str().expect("utf-8 path"),
    ]))
    .unwrap();
    assert!(
        ansi.contains("a\\    {b}"),
        "the escaped tab stays inside the word: {ansi:?}"
    );
}

/// `tcl opt` applies only the rewrites the document's policy shows (issue
/// #2062): a `# noqa` on the command keeps its fold off, a top-of-file
/// `# tcl-lsp: disable=*` keeps every rewrite off, and two inputs whose
/// directives differ are optimised each under its own policy rather than
/// folded into one text where the first file's directive would govern the
/// second.
#[test]
fn opt_applies_only_the_rewrites_the_policy_shows() {
    let scratch = Scratch::new("opt-policy");
    let empty = scratch.write("xdg/.keep", "");
    let xdg = empty.parent().expect("xdg").as_os_str();
    let env: &[(&str, &std::ffi::OsStr)] = &[("XDG_CONFIG_HOME", xdg)];
    // O101 folds the constant expression; a global stays a live store.
    let folding = "set x [expr {1 + 2}]\n";

    let plain = String::from_utf8(run_tcl_env(&["opt", "--source", folding], env)).unwrap();
    assert!(plain.contains("set x 3"), "the control folds: {plain}");

    let marked = format!("# noqa: O101\n{folding}");
    let kept = String::from_utf8(run_tcl_env(&["opt", "--source", &marked], env)).unwrap();
    assert!(
        kept.contains("[expr {1 + 2}]"),
        "a `# noqa` on the command keeps the fold off: {kept}"
    );

    let silenced = scratch.write("silenced.tcl", &format!("# tcl-lsp: disable=*\n{folding}"));
    let open = scratch.write("open.tcl", folding);
    let both = String::from_utf8(run_tcl_env(
        &["opt", silenced.to_str().unwrap(), open.to_str().unwrap()],
        env,
    ))
    .unwrap();
    assert!(
        both.contains("[expr {1 + 2}]"),
        "the silenced file's expression survives: {both}"
    );
    assert!(
        both.contains("set x 3"),
        "the open file's expression folds under its own policy: {both}"
    );
}

/// The owner's ruling: `--profile` is the profile in force over every
/// configuration file, and a file's `[optimiser] profile` — the project's,
/// then the global's — applies only when the flag is omitted
/// (`docs/design/compiler/diagnostic-policy.md` § Configuration).
#[test]
fn opt_a_named_profile_overrules_the_project_file() {
    let scratch = Scratch::new("opt-profile");
    let config = scratch.write("xdg/tcl-lsp/config.ini", "[optimiser]\nprofile = full\n");
    let xdg = config
        .parent()
        .and_then(|p| p.parent())
        .expect("xdg root")
        .as_os_str();
    let env: &[(&str, &std::ffi::OsStr)] = &[("XDG_CONFIG_HOME", xdg)];
    let folding = "set x [expr {1 + 2}]\n";
    scratch.write("proj/.tcl-lsp.ini", "[optimiser]\nprofile = readability\n");
    let inside = scratch.write("proj/fold.tcl", folding);
    let outside = scratch.write("loose/fold.tcl", folding);
    let opt = |args: &[&str]| String::from_utf8(run_tcl_env(args, env)).unwrap();

    let named = opt(&["opt", "--profile", "full", inside.to_str().unwrap()]);
    assert!(
        named.contains("set x 3"),
        "`--profile full` folds over the project's `readability`: {named}"
    );
    let unnamed = opt(&["opt", inside.to_str().unwrap()]);
    assert!(
        unnamed.contains("[expr {1 + 2}]"),
        "with no `--profile` the project's `readability` runs: {unnamed}"
    );

    let global = opt(&["opt", "--profile", "readability", outside.to_str().unwrap()]);
    assert!(
        global.contains("[expr {1 + 2}]"),
        "`--profile readability` wins over the global `full` too: {global}"
    );
    let defaulted = opt(&["opt", outside.to_str().unwrap()]);
    assert!(
        defaulted.contains("set x 3"),
        "outside the project the global `full` is the default: {defaulted}"
    );
}

/// The pass count is the profile in force's: a project `aggressive` runs a
/// second pass that removes the store the first pass's folds left unused
/// (O126), and a named `full` over it is one pass.
#[test]
fn opt_runs_the_passes_of_the_profile_in_force() {
    let scratch = Scratch::new("opt-passes");
    let empty = scratch.write("xdg/.keep", "");
    let xdg = empty.parent().expect("xdg").as_os_str();
    let env: &[(&str, &std::ffi::OsStr)] = &[("XDG_CONFIG_HOME", xdg)];
    scratch.write("proj/.tcl-lsp.ini", "[optimiser]\nprofile = aggressive\n");
    let file = scratch.write(
        "proj/chain.tcl",
        "proc p {} {\n    set a [expr {1 + 2}]\n    set b [expr {$a * 2}]\n    return $b\n}\n",
    );
    let file = file.to_str().unwrap();

    let fixpoint = String::from_utf8(run_tcl_env(&["opt", file], env)).unwrap();
    assert!(
        fixpoint.contains("# O126"),
        "the project's `aggressive` runs a second pass: {fixpoint}"
    );
    let single = String::from_utf8(run_tcl_env(&["opt", "--profile", "full", file], env)).unwrap();
    assert!(
        !single.contains("# O126") && single.contains("# O100"),
        "a named `full` is one pass that still folds: {single}"
    );
}

/// A row's `xdg/tcl-lsp/config.ini`, `proj/.tcl-lsp.ini` and
/// `proj/<name>.tcl` (the program, or the bytes for an abstaining document)
/// — the two truth-table passes' shared scratch layout
/// (`docs/design/compiler/diagnostic-policy.md` § The truth table). Returns
/// the input file's path and the `XDG_CONFIG_HOME` directory the run
/// resolves the global layer under.
fn truth_table_scratch(
    scratch: &Scratch,
    row: &tcl_lsp_core::diagnostic_policy::truth_table::Row,
) -> (String, std::ffi::OsString) {
    use tcl_lsp_core::diagnostic_policy::truth_table::Row;

    let config = scratch.write("xdg/tcl-lsp/config.ini", &Row::ini(row.global));
    let xdg = config
        .parent()
        .and_then(std::path::Path::parent)
        .expect("xdg root")
        .to_owned()
        .into_os_string();
    scratch.write("proj/.tcl-lsp.ini", &Row::ini(row.project));
    let rel = format!("proj/{}.tcl", row.name);
    let file = match row.bytes {
        Some(bytes) => scratch.write_bytes(&rel, bytes),
        None => scratch.write(&rel, row.program),
    };
    let file = file.to_str().expect("utf-8 scratch path").to_owned();
    (file, xdg)
}

/// The slot's `--disable` / `--enable` codes as repeated flag pairs,
/// appended to `args`.
fn push_slot_flags(
    args: &mut Vec<String>,
    flags: &tcl_lsp_core::diagnostic_policy::truth_table::SlotFlags,
) {
    for code in &flags.disable {
        args.push("--disable".to_owned());
        args.push(code.clone());
    }
    for code in &flags.enable {
        args.push("--enable".to_owned());
        args.push(code.clone());
    }
}

/// The diagnostic-policy truth table's diagnostics rows, run through the
/// built `tcl diag --show-suppressed`: each row's observed diagnostics and
/// suppressions hold against what `Surface::Cli` expects of it
/// (`docs/design/compiler/diagnostic-policy.md` § The truth table). One
/// spawn per row; not in the smoke tier.
#[test]
fn truth_table_rows_render_through_tcl_diag() {
    use tcl_compiler::analyser::Severity;
    use tcl_compiler::compiler_checks::DiagCode;
    use tcl_lsp_core::diagnostic_policy::truth_table::{
        Observed, ObservedState, ROWS, Surface, check,
    };

    /// The CLI's `severity` label back to the producers' [`Severity`]: the
    /// one lossy step (`"info"` for both `Info` and `Suggestion`) matches no
    /// row, since only `Error` and `Warning` are ever asserted with `ShownAt`.
    fn severity_of(label: &str) -> Option<Severity> {
        match label {
            "error" => Some(Severity::Error),
            "warning" => Some(Severity::Warning),
            "info" => Some(Severity::Info),
            "hint" => Some(Severity::Hint),
            _ => None,
        }
    }

    /// One file's `diagnostics` and `suppressed` rows (from `--json
    /// --show-suppressed`) as observations: `diag`'s lines are already
    /// 1-based, and a gap's `line` is `null`. A not-run row is one
    /// observation per code it lists.
    fn observed_in(file: &serde_json::Value) -> Vec<Observed> {
        let mut observed: Vec<Observed> = file["diagnostics"]
            .as_array()
            .expect("diagnostics array")
            .iter()
            .filter_map(|d| {
                Some(Observed {
                    code: d["code"].as_str()?.parse::<DiagCode>().ok()?,
                    line: d["line"].as_u64().and_then(|n| u32::try_from(n).ok()),
                    state: ObservedState::Shown(d["severity"].as_str().and_then(severity_of)),
                })
            })
            .collect();
        for s in file["suppressed"]
            .as_array()
            .expect("suppressed array (--show-suppressed was given)")
        {
            let reason = s["reason"].as_str().unwrap_or_default().to_owned();
            if let Some(codes) = s["codes"].as_array() {
                let producer = s["producer"].as_str().unwrap_or_default();
                observed.extend(codes.iter().filter_map(|code| {
                    Some(Observed {
                        code: code.as_str()?.parse::<DiagCode>().ok()?,
                        line: None,
                        state: ObservedState::NotRun {
                            producer: producer.to_owned(),
                            reason: reason.clone(),
                        },
                    })
                }));
            } else if let Some(code) = s["code"]
                .as_str()
                .and_then(|code| code.parse::<DiagCode>().ok())
            {
                observed.push(Observed {
                    code,
                    line: s["line"].as_u64().and_then(|n| u32::try_from(n).ok()),
                    state: ObservedState::Suppressed(reason),
                });
            }
        }
        observed
    }

    let mut failures: Vec<String> = Vec::new();
    for row in ROWS.iter().filter(|row| row.runs_on(Surface::Cli)) {
        let scratch = Scratch::new("truth-table-diag");
        let (file, xdg) = truth_table_scratch(&scratch, row);
        let mut args: Vec<String> = vec![
            "diag".to_owned(),
            "--json".to_owned(),
            "--show-suppressed".to_owned(),
            "--dialect".to_owned(),
            row.dialect.to_owned(),
        ];
        push_slot_flags(&mut args, &row.slot_flags());
        args.push(file);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();

        let stdout = run_tcl_env(&arg_refs, &[("XDG_CONFIG_HOME", xdg.as_os_str())]);
        let report: serde_json::Value = serde_json::from_slice(&stdout).unwrap_or_else(|err| {
            panic!(
                "row `{}`: diag --json ({err}): {}",
                row.name,
                String::from_utf8_lossy(&stdout)
            )
        });
        let file_report = report
            .as_array()
            .and_then(|files| files.first())
            .unwrap_or_else(|| panic!("row `{}`: no file in the report: {report}", row.name));

        if let Err(failure) = check(row, Surface::Cli, &observed_in(file_report)) {
            failures.push(failure);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The truth table's rewrite rows, run through the built `tcl opt`: the
/// fold applies exactly when `Surface::CliRewrite` wants it shown
/// (`docs/design/compiler/diagnostic-policy.md` § The truth table). One
/// spawn per row; not in the smoke tier.
#[test]
fn truth_table_rewrite_rows_render_through_tcl_opt() {
    use tcl_lsp_core::diagnostic_policy::truth_table::{
        Observed, ObservedState, ROWS, Surface, check,
    };

    let mut failures: Vec<String> = Vec::new();
    for row in ROWS.iter().filter(|row| row.runs_on(Surface::CliRewrite)) {
        let scratch = Scratch::new("truth-table-opt");
        let (file, xdg) = truth_table_scratch(&scratch, row);
        let flags = row.slot_flags();
        let mut args: Vec<String> = vec!["opt".to_owned()];
        if let Some(profile) = &flags.profile {
            args.push("--profile".to_owned());
            args.push(profile.clone());
        }
        push_slot_flags(&mut args, &flags);
        args.push(file);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();

        let stdout = run_tcl_env(&arg_refs, &[("XDG_CONFIG_HOME", xdg.as_os_str())]);
        let applied = String::from_utf8_lossy(&stdout).contains("set x 3");
        let observed: Vec<Observed> = row
            .expected(Surface::CliRewrite)
            .iter()
            .map(|expect| Observed {
                code: expect.code,
                line: expect.line,
                state: ObservedState::Applied(applied),
            })
            .collect();
        if let Err(failure) = check(row, Surface::CliRewrite, &observed) {
            failures.push(failure);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `--dialect` takes every selectable environment's canonical id (`jim`, `tk`,
/// a tool shell), an alias (`vivado`, `jimsh`), an editor language id
/// (`tcl-jim`) and a language id that only selects an environment (`tcl-bpf`,
/// `tcl-libero`, `tcl-spec`, `tcl-apl`), and rejects anything else.
#[test]
fn the_dialect_flag_takes_the_registry_names_and_rejects_the_rest() {
    for dialect in [
        "jim",
        "tk",
        "xilinx-eda-tcl",
        "vivado",
        "jimsh",
        "tcl-jim",
        "tcl-bpf",
        "tcl-libero",
        "tcl-spec",
        "tcl-apl",
    ] {
        run_tcl(&["diag", "--dialect", dialect, "--source", "puts hello"]);
    }
    let rejected = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--dialect", "nonsense", "--source", "puts hello"])
        .output()
        .expect("failed to spawn tcl binary");
    assert!(!rejected.status.success(), "an unknown dialect is refused");
    let stderr = String::from_utf8_lossy(&rejected.stderr);
    for name in ["jim", "tk", "tcl9.1", "xilinx-eda-tcl"] {
        assert!(stderr.contains(name), "the list omits `{name}`: {stderr}");
    }
}

/// Every verb that takes `--dialect` validates it through the one resolver,
/// so the verbs that build their own values (`command-info`, `registry-dump`,
/// `help`, `pkg discover`, `diff`) accept a language id that only selects an
/// environment and refuse an unknown name. `help --dialect all` is the filter's
/// own default and names no environment.
#[test]
fn every_dialect_flag_reaches_the_one_resolver() {
    let dialect = "tcl-libero";
    run_tcl(&["command-info", "puts", "--dialect", dialect]);
    run_tcl(&["registry-dump", "--dialect", dialect, "-o", "-"]);
    run_tcl(&["help", "diagnostics", "--dialect", dialect]);
    run_tcl(&[
        "diff",
        "--left-source",
        "puts a",
        "--right-source",
        "puts a",
        "--dialect",
        dialect,
    ]);
    run_tcl(&["help", "diagnostics", "--dialect", "all"]);
    for verb in [
        &["command-info", "puts"][..],
        &["registry-dump"],
        &["help", "diagnostics"],
        &[
            "diff",
            "--left-source",
            "puts a",
            "--right-source",
            "puts a",
        ],
    ] {
        let rejected = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args(verb)
            .args(["--dialect", "nonsense"])
            .output()
            .expect("failed to spawn tcl binary");
        assert!(!rejected.status.success(), "{verb:?} refuses `nonsense`");
        let stderr = String::from_utf8_lossy(&rejected.stderr);
        assert!(stderr.contains("unknown dialect `nonsense`"), "{stderr}");
    }
}

/// `tcl diag --help` lists the canonical ids with their descriptions although
/// the argument gates no value, and says the list is not exhaustive.
#[test]
fn the_dialect_help_lists_the_canonical_ids() {
    let help = String::from_utf8(run_tcl(&["diag", "--help"])).expect("help is UTF-8");
    for name in ["tcl8.6", "f5-irules", "jim", "tk", "xilinx-eda-tcl"] {
        assert!(help.contains(&format!("- {name}: ")), "{name}: {help}");
    }
    let flowed = help.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flowed.contains("discovered `.tclspec` packs"), "{help}");
}

/// The shell completion scripts still offer the canonical ids as `--dialect`
/// values, though the argument accepts any name.
#[test]
fn the_completion_scripts_offer_the_canonical_ids() {
    for shell in ["bash", "zsh", "fish"] {
        let script =
            String::from_utf8(run_tcl(&["completion", shell])).expect("a completion script");
        for name in ["tcl8.6", "f5-irules", "xilinx-eda-tcl"] {
            assert!(script.contains(name), "{shell}: {name}");
        }
    }
}

/// A scratch workspace, removed on drop.
struct Workspace(PathBuf);

impl Workspace {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("tcl-cli-{tag}-{nanos}"));
        std::fs::create_dir_all(&root).expect("scratch workspace");
        Workspace(root)
    }

    fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().expect("a parent directory")).expect("directory");
        std::fs::write(&path, text).expect("write file");
        path
    }

    /// `tcl` run in this workspace with the user pack tier pointed at an
    /// empty directory, so the result does not depend on the host's packs.
    fn tcl(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tcl"))
            .current_dir(&self.0)
            .env("XDG_CONFIG_HOME", self.0.join("empty-config"))
            .args(args)
            .output()
            .expect("failed to spawn tcl binary")
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A pack declaring one tool shell on a Tcl 8.6 core.
const MYPACK: &str = "speclib mypack 2.0 {\n\
    environment mypack-shell {\n\
        display_name {Mypack Shell}\n\
        core         tcl 8.6\n\
        alias        mypack\n\
    }\n\
}\n";

/// An environment a workspace pack declares is a `--dialect` value: the
/// argument is validated after the packs are published, not while the command
/// line is parsed.
#[test]
fn diag_accepts_an_environment_a_workspace_pack_declares() {
    let workspace = Workspace::new("pack-dialect");
    workspace.write(".tcl-lsp/mypack.tclspec", MYPACK);
    workspace.write("doc.tcl", "puts hello\n");
    for name in ["mypack-shell", "mypack"] {
        let output = workspace.tcl(&["diag", "--dialect", name, "doc.tcl"]);
        assert!(
            output.status.success(),
            "`--dialect {name}`: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// The same name is refused where no pack declares it, and a refusal in the
/// pack's own workspace lists the environment the pack added.
#[test]
fn diag_refuses_a_pack_environment_no_pack_declares() {
    let bare = Workspace::new("no-pack-dialect");
    bare.write("doc.tcl", "puts hello\n");
    let output = bare.tcl(&["diag", "--dialect", "mypack-shell", "doc.tcl"]);
    assert!(!output.status.success(), "an undeclared name is refused");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unknown dialect `mypack-shell`"),
        "{stderr}"
    );
    assert!(!valid_names(&stderr).contains(&"mypack-shell"), "{stderr}");

    let with_pack = Workspace::new("pack-dialect-listed");
    with_pack.write(".tcl-lsp/mypack.tclspec", MYPACK);
    with_pack.write("doc.tcl", "puts hello\n");
    let output = with_pack.tcl(&["diag", "--dialect", "nonsense", "doc.tcl"]);
    assert!(!output.status.success(), "an unknown name is refused");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(valid_names(&stderr).contains(&"mypack-shell"), "{stderr}");
}

/// The canonical ids an unknown-dialect refusal lists.
fn valid_names(stderr: &str) -> Vec<&str> {
    stderr
        .split("valid names are ")
        .nth(1)
        .and_then(|rest| rest.split(" (").next())
        .expect("the refusal lists the valid names")
        .split(',')
        .map(str::trim)
        .collect()
}

/// Jim's class, static-variable `proc`, `loop` and `sleep` in one document.
const JIM_PROGRAM: &str = concat!(
    "class system {model \"\"}\n",
    "proc {system model} {} {{model \"\"}} {\n",
    "\tif {$model ne \"\"} { return $model }\n",
    "\tif {[catch {set fp [open /etc/model r]}]} {\n",
    "\t\tset model {HD[R]}\n",
    "\t} else {\n",
    "\t\tset model [string trim [read $fp]]\n",
    "\t\tclose $fp\n",
    "\t}\n",
    "\treturn $model\n",
    "}\n",
    "loop i 0 3 { puts $i }\n",
    "sleep 0.1\n",
    "set s [system new]\n",
    "puts [$s model]\n",
);

/// Write `text` to a scratch `doc.tcl`, run `tcl diag --json` over it with
/// `extra` arguments, and return the exit code with the `(severity, code)` rows.
fn diag_severities(tag: &str, text: &str, extra: &[&str]) -> (Option<i32>, Vec<(String, String)>) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tcl-cli-dialect-{tag}-{nanos}"));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let path = dir.join("doc.tcl");
    std::fs::write(&path, text).expect("write document");

    let mut args = vec!["diag", path.to_str().expect("utf-8 path"), "--json"];
    args.extend_from_slice(extra);
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(&args)
        .output()
        .expect("failed to spawn tcl binary");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "diag JSON: {e}\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let rows = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .map(|d| {
            (
                d["severity"].as_str().expect("severity").to_owned(),
                d["code"].as_str().expect("code").to_owned(),
            )
        })
        .collect();
    std::fs::remove_dir_all(&dir).ok();
    (output.status.code(), rows)
}

/// The rows that make `tcl diag` exit non-zero.
fn problems(rows: &[(String, String)]) -> Vec<&(String, String)> {
    rows.iter()
        .filter(|(severity, _)| severity == "error" || severity == "warning")
        .collect()
}

/// Under `--dialect jim` the program draws no error or warning.
#[test]
fn diag_accepts_the_jim_program_under_the_jim_dialect() {
    let (code, rows) = diag_severities("jim-flag", JIM_PROGRAM, &["--dialect", "jim"]);
    assert_eq!(code, Some(0), "{rows:?}");
    assert_eq!(problems(&rows), Vec::<&(String, String)>::new(), "{rows:?}");
}

/// The control for the Jim runs: the same program under Tcl 8.6 is refused, so
/// the clean result above comes from the dialect and not from a `diag` that
/// reports nothing. The four-word `proc` is an arity error and `loop` and
/// `sleep` are Jim's commands, disabled in a Tcl document.
#[test]
fn diag_rejects_the_jim_program_under_tcl86() {
    let (code, rows) = diag_severities("jim-tcl86", JIM_PROGRAM, &["--dialect", "tcl8.6"]);
    assert_eq!(code, Some(1), "{rows:?}");
    let codes: Vec<&str> = rows.iter().map(|(_, c)| c.as_str()).collect();
    assert!(codes.contains(&"E003"), "{rows:?}");
    assert!(codes.contains(&"W002"), "{rows:?}");
}

/// A `jimsh` shebang selects Jim with no `--dialect` flag.
#[test]
fn diag_analyses_a_jimsh_shebang_document_as_jim() {
    let text = format!("#!/usr/bin/env jimsh\n{JIM_PROGRAM}");
    let (code, rows) = diag_severities("jim-shebang", &text, &[]);
    assert_eq!(code, Some(0), "{rows:?}");
    assert_eq!(problems(&rows), Vec::<&(String, String)>::new(), "{rows:?}");
}

/// A tool shell's alias is accepted as the dialect.
#[test]
fn diag_accepts_the_vivado_alias() {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--dialect", "vivado", "--source", "puts hello"])
        .output()
        .expect("failed to spawn tcl binary");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A name that selects no environment fails and lists the twenty-one canonical
/// ids a user can select, and no others.
#[test]
fn diag_lists_exactly_the_selectable_ids_for_an_unknown_dialect() {
    let workspace = Workspace::new("unknown-dialect");
    let output = workspace.tcl(&["diag", "--dialect", "nonsense", "--source", "puts hello"]);
    assert!(!output.status.success(), "an unknown dialect is refused");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let listed: std::collections::BTreeSet<&str> = valid_names(&stderr).into_iter().collect();
    let expected: std::collections::BTreeSet<&str> = [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "f5-irules",
        "f5-iapps",
        "f5-tmsh",
        "f5-bigip",
        "jim",
        "bpf",
        "expect",
        "spectcl",
        "sslictcl",
        "tk",
        "xilinx-eda-tcl",
        "intel-quartus-eda-tcl",
        "mentor-eda-tcl",
        "microchip-libero-eda-tcl",
        "synopsys-eda-tcl",
        "cadence-eda-tcl",
    ]
    .into_iter()
    .collect();
    assert_eq!(expected.len(), 21);
    assert_eq!(listed, expected, "{stderr}");
}

/// Every dialect the constant folder is asked to answer for: the unnamed
/// default, each core release and Jim.
const FOLD_DIALECTS: [Option<&str>; 7] = [
    None,
    Some("tcl8.4"),
    Some("tcl8.5"),
    Some("tcl8.6"),
    Some("tcl9.0"),
    Some("tcl9.1"),
    Some("jim"),
];

/// Run `tcl VERB --source SOURCE` under `dialect`, tolerating a non-zero exit
/// (findings) but never an abort: a panic exits 101 with `panicked at` on
/// stderr. Returns stdout.
fn run_on_source_without_panic(verb_args: &[&str], dialect: Option<&str>, source: &str) -> String {
    let mut command = tcl();
    command.args(verb_args);
    if let Some(dialect) = dialect {
        command.args(["--dialect", dialect]);
    }
    let output = command
        .args(["--source", source])
        .output()
        .expect("failed to spawn tcl binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.code() != Some(101) && !stderr.contains("panicked"),
        "tcl {verb_args:?} --dialect {dialect:?} aborted on {source:?}: {stderr}"
    );
    String::from_utf8(output.stdout).expect("utf-8 output")
}

/// Tcl 8 reads a leading-zero repeat count as octal and Tcl 9 reads it
/// as decimal. Source rewrites preserve the count where the releases disagree.
#[test]
fn repeat_with_a_release_dependent_count_is_left_to_run_2438() {
    for dialect in FOLD_DIALECTS.into_iter().filter(|d| *d != Some("jim")) {
        for source in [
            "puts [list [string length [string repeat a 010]] [string index [string repeat a 010] 8]]",
            "puts [string index [string repeat a 09] 9]",
        ] {
            let optimised =
                run_on_source_without_panic(&["opt", "--profile", "full"], dialect, source);
            assert!(optimised.contains(source), "{dialect:?}: {optimised}");
        }
        let optimised = run_on_source_without_panic(
            &["opt", "--profile", "full"],
            dialect,
            "puts [string repeat a 3]",
        );
        assert!(optimised.contains("puts aaa\n"), "{dialect:?}: {optimised}");
    }
}

/// #2401: `abs` of the most negative wide is `2^63`, past what the folder's
/// math-call shape can carry. `tcl opt` and `tcl diag` aborted on it in every
/// dialect. The call is left to run — tclsh 8.5 to 9.1 print
/// `9223372036854775808`, 8.4 raises `ARITH IOVERFLOW`, and jimsh 0.84 wraps
/// to `-9223372036854775808`, so no single folded constant is right — and the
/// same holds wherever the operand reaches `abs` by another spelling.
#[test]
fn opt_and_diag_decline_abs_of_the_most_negative_wide_in_every_dialect() {
    for expr in [
        "abs(-9223372036854775808)",
        "abs(-9223372036854775807-1)",
        "int(abs(-9223372036854775808)) - 1",
    ] {
        let program = format!("set x [expr {{{expr}}}]\nputs $x\n");
        for dialect in FOLD_DIALECTS {
            let optimised =
                run_on_source_without_panic(&["opt", "--profile", "full"], dialect, &program);
            assert!(
                optimised.contains(&format!("expr {{{expr}}}")),
                "`{expr}` must be left to run under {dialect:?}: {optimised}"
            );
        }
    }
    let program = "set x [expr {abs(-9223372036854775808)}]\nputs $x\n";
    for dialect in FOLD_DIALECTS {
        run_on_source_without_panic(&["diag"], dialect, program);
    }
}

/// Beside #2401, the remaining wide-edge folds: `-(-9223372036854775808)`
/// and the quotient of it by `-1` promote to a bignum, which only a target
/// that widens (8.5 onward) folds; and `i64::MIN % -1` is `0` from 8.5 but a
/// hardware divide trap that kills tclsh 8.4 and jimsh (`SIGFPE`, measured),
/// so those never fold it to `0`. With no release named 8.4 is one of the
/// targets, so none of the three folds (#2373).
#[test]
fn opt_folds_the_wide_edges_only_where_the_release_computes_them() {
    for (expr, widened) in [
        ("-(-9223372036854775808)", "9223372036854775808"),
        ("(-9223372036854775807 - 1) / -1", "9223372036854775808"),
        ("(-9223372036854775807 - 1) % -1", "0"),
    ] {
        let program = format!("puts [expr {{{expr}}}]\n");
        for dialect in FOLD_DIALECTS {
            let optimised =
                run_on_source_without_panic(&["opt", "--profile", "full"], dialect, &program);
            let folds = matches!(dialect, Some("tcl8.5" | "tcl8.6" | "tcl9.0" | "tcl9.1"));
            assert_eq!(
                optimised.contains(&format!("puts {widened}\n")),
                folds,
                "`{expr}` under {dialect:?}: {optimised}"
            );
            if !folds {
                assert!(optimised.contains(expr), "{dialect:?}: {optimised}");
            }
        }
    }
}

/// #2435: a decimal spelling outside the double range is a double from 8.5 and
/// not on 8.4, whose `strtod` reports `ERANGE`. Jim refuses it too, but names
/// no core release, so the fold declines there, as it does with no release
/// named, where 8.4 is one of the targets (#2373). Every row measured on tclsh
/// 8.4.20 / 8.5.19 / 8.6.18 / 9.0.4 / 9.1.0 and jimsh 0.84.
#[test]
fn opt_folds_string_is_double_range_errors_per_release() {
    for spelling in ["1e400", "-1e-400", "-strict 1e400", "4.9e-324"] {
        let program = format!("puts [string is double {spelling}]\n");
        for dialect in FOLD_DIALECTS {
            let optimised =
                run_on_source_without_panic(&["opt", "--profile", "full"], dialect, &program);
            match dialect {
                Some("tcl8.4") => assert!(
                    optimised.contains("puts 0\n"),
                    "8.4 reads `{spelling}` as no double: {optimised}"
                ),
                None | Some("jim") => assert!(
                    optimised.contains(&format!("string is double {spelling}")),
                    "{dialect:?} names no release to fold under: {optimised}"
                ),
                _ => assert!(
                    optimised.contains("puts 1\n"),
                    "{dialect:?} takes `{spelling}` as the rounded double: {optimised}"
                ),
            }
        }
    }
}

/// The boundary doubles and a zero mantissa are doubles on every release, and
/// `expr` on a range-error literal is left to run under 8.4 (it raises
/// `ARITH OVERFLOW` / `UNDERFLOW` there) while 8.5 onward read the value.
#[test]
fn opt_keeps_in_range_doubles_and_declines_an_8_4_range_error_literal() {
    for spelling in ["1.7976931348623157e308", "0e999", "0.0e-400", "Inf"] {
        let program = format!("puts [string is double {spelling}]\n");
        for dialect in [Some("tcl8.4"), Some("tcl9.0")] {
            let optimised =
                run_on_source_without_panic(&["opt", "--profile", "full"], dialect, &program);
            assert!(
                optimised.contains("puts 1\n"),
                "`{spelling}` is a double under {dialect:?}: {optimised}"
            );
        }
    }
    let program = "puts [expr {4.9e-324}]\n";
    let on_84 = run_on_source_without_panic(&["opt", "--profile", "full"], Some("tcl8.4"), program);
    assert!(on_84.contains("expr {4.9e-324}"), "{on_84}");
    let on_85 = run_on_source_without_panic(&["opt", "--profile", "full"], Some("tcl8.5"), program);
    assert!(on_85.contains("puts 5e-324\n"), "{on_85}");
}

/// Sources and the expected T100 position (1-based line, column) for
/// [`diag_follows_taint_through_a_same_frame_alias`].
const SAME_FRAME_ALIAS_CASES: [(&str, Option<(u64, u64)>); 79] = [
    (
        "proc p {} {\n    set x clean\n    upvar 0 x y\n    set y [gets stdin]\n    eval $x\n}\np\n",
        Some((5, 10)),
    ),
    (
        "proc p {} {\n    global g\n    set g clean\n    set ::g [gets stdin]\n    eval $g\n}\np\n",
        Some((5, 10)),
    ),
    (
        "proc p {} {\n    global g\n    set ::g clean\n    set g [gets stdin]\n    eval $::g\n}\np\n",
        Some((5, 10)),
    ),
    ("set x clean\nset ::x [gets stdin]\neval $x\n", Some((3, 6))),
    (
        "set x clean\nset ::x [gets stdin]\neval $::x\n",
        Some((3, 6)),
    ),
    (
        "proc p {} {\n    upvar 1 c a\n    upvar 1 c b\n    set a [gets stdin]\n    eval $b\n}\np\n",
        Some((5, 10)),
    ),
    (
        "proc p {} {\n    upvar 0 x y\n    set y [gets stdin]\n    set x {puts clean}\n    eval $y\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    upvar 0 x y\n    eval $x\n    set y [gets stdin]\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    upvar 0 z y\n    set y [gets stdin]\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    upvar 1 c a\n    set a [gets stdin]\n    set c {puts clean}\n    eval $c\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x [gets stdin]\n    upvar 0 x a\n    upvar 0 y a\n    set y clean\n    eval $x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    upvar 0 x a\n    upvar 0 y a\n    set a [gets stdin]\n    eval $y\n}\np\n",
        Some((5, 10)),
    ),
    (
        "proc p {} {\n    set x [gets stdin]\n    upvar 0 x a\n    upvar 0 y a\n    set x {puts clean}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "set ::x clean\nvariable x [gets stdin]\neval $x\n",
        Some((3, 6)),
    ),
    (
        "proc p {} {\n    upvar 0 x a\n    set ignored [upvar 0 y a]\n    set a [gets stdin]\n    set x clean\n    eval $a\n}\np\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    global :x\n    set :x [gets stdin]\n    set ::x clean\n    eval ${:x}\n}\np\n",
        Some((5, 10)),
    ),
    (
        "proc upvar args {}\nproc p {} {\n    set x [gets stdin]\n    upvar 0 x y\n    set y clean\n    eval $x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    global x\n    set x {puts clean}\n    eval $::x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    upvar 0 x y\n    set y [gets stdin]\n    eval $x\n}\np\n",
        Some((5, 10)),
    ),
    (
        "proc p {c} {\n    if {$c} {upvar 0 x y}\n    set x {puts clean}\n    set y [gets stdin]\n    eval $x\n}\np 1\n",
        Some((5, 10)),
    ),
    (
        "proc p {} {\n    set ignored [upvar 0 x y]\n    set x {puts clean}\n    set y [gets stdin]\n    eval $x\n}\np\n",
        Some((5, 10)),
    ),
    (
        "proc p {} {\n    namespace upvar :: q x\n    set x {puts clean}\n    set ::q [gets stdin]\n    eval $x\n}\np\n",
        Some((5, 10)),
    ),
    (
        "namespace eval ns {}\nproc p {} {\n    namespace upvar ::ns q x\n    set x {puts clean}\n    set ::ns::q [gets stdin]\n    eval $x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "namespace eval ns {}\nproc p {} {\n    namespace upvar ::ns q x\n    set x {puts clean}\n    set ::ns::r [gets stdin]\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x [gets stdin]\n    set script {$x}\n    upvar 0 z a\n    set z clean\n    [eval $script] $a\n}\np\n",
        Some((6, 5)),
    ),
    (
        "proc p {pair} {\n    upvar 0 x a\n    upvar 0 {*}$pair\n    set a [gets stdin]\n    set x clean\n    eval $a\n}\np {y a}\n",
        Some((6, 10)),
    ),
    (
        "proc p {t} {\n    upvar 0 x a\n    upvar 0 $t a\n    set a [gets stdin]\n    set x clean\n    eval $a\n}\np y\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    set n 1\n    set x [gets stdin]\n    if {$n > 5} {upvar 0 x y}\n    set y {puts clean}\n    eval $y\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x [gets stdin]\n    set a clean\n    unset a\n    upvar 0 x a\n    eval $x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    set x [gets stdin]\n    upvar 0 x a\n    set a {puts clean}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    upvar 0 x y\n    set x clean\n    set y [gets stdin]\n    if {1} {set x {puts clean}}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {c} {\n    upvar 0 x y\n    set x clean\n    set y [gets stdin]\n    if {$c} {set x {puts clean}}\n    eval $x\n}\np 0\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    upvar 0 x a\n    set z [gets stdin]\n    set a {puts clean}\n    upvar 0 z a\n    eval $a\n}\np\n",
        Some((6, 10)),
    ),
    (
        "set x [gets stdin]\nset script {$x}\nset ::script {$x}\n[eval $script]\n",
        Some((4, 1)),
    ),
    (
        "proc p {} {\n    set y [list puts clean]\n    set x [gets stdin]\n    eval $y\n    unset y\n    upvar 0 x y\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    upvar 0 x a\n    set a [gets stdin]\n    set x \"puts clean[upvar 0 x a]\"\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    upvar 0 x a\n    set a [gets stdin]\n    set a \"puts clean[upvar 0 x a]\"\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    upvar 0 x a\n    set a [gets stdin]\n    upvar 0 x a\n    set a {puts clean}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    upvar 0 x a\n    set a {puts clean}\n    upvar 0 x a\n    set a [gets stdin]\n    eval $x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set a [gets stdin]\n    unset a\n    upvar 0 x a\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x [gets stdin]\n    set a {puts clean}\n    unset a\n    upvar 0 x a\n    eval $a\n}\np\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set a [gets stdin]\n    unset a\n    upvar 0 x a\n    upvar 0 a b\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    upvar 0 a b\n    set a [gets stdin]\n    eval $b\n    unset a\n    upvar 0 x a\n}\np\n",
        Some((4, 10)),
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set a [gets stdin]\n    unset a\n    upvar 0 x a\n    upvar 0 a b\n    eval $b\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set y [list puts clean]\n    set x [gets stdin]\n    upvar 0 x a\n    eval $y\n    unset y\n    upvar 0 x y\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    upvar 0 a b\n    set b [gets stdin]\n    eval $a\n    unset a\n    upvar 0 x a\n}\np\n",
        Some((4, 10)),
    ),
    (
        "set x [list puts clean]\nset ::x [list puts clean]\nset a [gets stdin]\nunset a\nupvar 0 x a\neval $::x\n",
        None,
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    upvar 0 z a\n    set a [gets stdin]\n    eval $x\n    unset z\n    upvar 0 x z\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set z [list puts clean]\n    upvar 0 x a y b[upvar 0 z a]\n    set a [gets stdin]\n    eval $z\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set z [list puts clean]\n    upvar 0 x a y b[upvar 0 z a]\n    set a [gets stdin]\n    eval $x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set z [list puts clean]\n    upvar 0 x a\n    set ignored [catch {error stop; upvar 0 z a}]\n    set a [gets stdin]\n    eval $x\n}\np\n",
        Some((7, 10)),
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set z [list puts clean]\n    upvar 0 x a\n    set ignored [catch {upvar 0 z a}]\n    set a [gets stdin]\n    eval $z\n}\np\n",
        Some((7, 10)),
    ),
    (
        "proc p {c} {\n    set x [gets stdin]\n    set z [list puts clean]\n    if {$c} {upvar 0 x a} else {upvar 0 z a}\n    set a {puts clean}\n    upvar 0 a b\n    eval $b\n}\np 1\np 0\n",
        None,
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set y [gets stdin]\n    upvar 0 x a\n    eval \"[upvar 0 y a]$a\"\n}\np\n",
        Some((5, 10)),
    ),
    (
        "proc p {c} {\n    set x [gets stdin]\n    set z [list puts clean]\n    if {$c} {upvar 0 x a} else {upvar 0 z a}\n    upvar 0 a b\n    set a {puts clean}\n    eval $b\n}\np 1\np 0\n",
        None,
    ),
    (
        "proc p {c} {\n    set x [gets stdin]\n    set z [list puts clean]\n    if {$c} {upvar 0 x a} else {upvar 0 z a}\n    set a {puts clean}\n    upvar 0 a a\n    eval $a\n}\np 1\np 0\n",
        None,
    ),
    (
        "set y [gets stdin]\nset z [list puts clean]\nupvar 0 y x\nupvar 0 z ::x\neval $x\n",
        None,
    ),
    (
        "set y [list puts clean]\nset z [gets stdin]\nupvar 0 y x\nupvar 0 z ::x\neval $x\n",
        Some((5, 6)),
    ),
    (
        "proc p {} {\n    global x\n    set x [gets stdin]\n    variable x\n    set x {puts clean}\n    eval $::x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    global x\n    set x {puts clean}\n    variable x\n    set x [gets stdin]\n    eval $::x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "namespace eval n {}\nproc n::p {} {\n    variable x\n    set x [gets stdin]\n    eval $::n::x\n}\nn::p\n",
        Some((5, 10)),
    ),
    (
        "proc p {} {\n    global x\n    set x [gets stdin]\n    variable ::x\n    set x {puts clean}\n    eval $::x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    global x\n    set x {puts clean}\n    variable ::x\n    set x [gets stdin]\n    eval $::x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "namespace eval n {}\nproc p {} {\n    variable n::x\n    set x [gets stdin]\n    eval $::n::x\n}\np\n",
        Some((5, 10)),
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set y [gets stdin]\n    set z [list puts clean]\n    upvar 0 x a\n    eval \"[upvar 0 y a]$a[upvar 0 z a]\"\n}\np\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set y [list puts clean]\n    upvar 0 x a\n    list [set a [gets stdin]] [upvar 0 y a]\n    eval $y\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set y [list puts clean]\n    upvar 0 x a\n    list [set a [gets stdin]] [upvar 0 y a]\n    eval $x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "proc p {} {\n    global x\n    set x [gets stdin]\n    upvar 1 ::x a\n    set a {puts clean}\n    eval $::x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    global x\n    set x {puts clean}\n    upvar 1 ::x a\n    set a [gets stdin]\n    eval $x\n}\np\n",
        Some((6, 10)),
    ),
    (
        "set x {puts clean}\nupvar 0 x a\nset a [gets stdin]\nupvar #0 x a\nset a {puts clean}\neval $x\n",
        None,
    ),
    (
        "set x {puts clean}\nupvar 0 x a\nset a {puts clean}\nupvar #0 x a\nset a [gets stdin]\neval $x\n",
        Some((6, 6)),
    ),
    (
        "proc p {} {\n    global :x\n    set :x {puts clean}\n    set ::x [gets stdin]\n    eval ${:x}\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    global :x\n    upvar #0 :x a\n    set a [gets stdin]\n    eval ${:x}\n}\np\n",
        Some((5, 10)),
    ),
    (
        "set :x {puts clean}\nset :::x [gets stdin]\neval ${:x}\n",
        None,
    ),
    (
        "set :x {puts clean}\nupvar #0 :x a\nset a [gets stdin]\neval ${:x}\n",
        Some((4, 6)),
    ),
    (
        "namespace eval n {}\nproc p {} {\n    global n::x\n    set x [gets stdin]\n    namespace upvar n x b\n    set b {puts clean}\n    eval $::n::x\n}\np\n",
        None,
    ),
    (
        "namespace eval n {}\nproc p {} {\n    global n::x\n    set x {puts clean}\n    namespace upvar n x b\n    set b [gets stdin]\n    eval $::n::x\n}\np\n",
        Some((7, 10)),
    ),
    (
        "namespace eval n {}\nproc p {} {\n    global n::x\n    set x [gets stdin]\n    upvar 0 n::x a\n    set a {puts clean}\n    eval $::n::x\n}\np\n",
        None,
    ),
    (
        "namespace eval n {}\nproc p {} {\n    global n::x\n    set x {puts clean}\n    upvar 0 n::x a\n    set a [gets stdin]\n    eval $::n::x\n}\np\n",
        Some((7, 10)),
    ),
];

/// Programs and the line of their T100, if any, for
/// [`diag_reports_t100_only_where_the_input_runs`].
const TAINT_REACH_CASES: [(&str, Option<u64>); 39] = [
    (
        "proc p {} {\n    set x {puts clean}\n    upvar 0 x y\n    foreach i {} {set y [gets stdin]}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    upvar 0 x y\n    set c 0; if {$c} {set y [gets stdin]}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    upvar 0 x y\n    for {set i 0} {$i < 0} {incr i} {set y [gets stdin]}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    upvar 0 x y\n    set n 3; if {$n > 5} {set y [gets stdin]}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    set c 0; if {$c} {set x [gets stdin]}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    foreach i {} {set x [gets stdin]}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    for {set i 0} {$i < 0} {incr i} {set x [gets stdin]}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    if {0} {set x [gets stdin]}\n    while {0} {set x [gets stdin]}\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {c} {\n    set x {puts clean}\n    if {$c} {set x [gets stdin]}\n    eval $x\n}\np 0\n",
        Some(4),
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    upvar 0 x y\n    foreach i {1} {set y [gets stdin]}\n    eval $x\n}\np\n",
        Some(5),
    ),
    (
        "proc p {} {\n    array set a {k {puts clean}}\n    upvar 0 a b\n    set b(k) [gets stdin]\n    eval $a(k)\n}\np\n",
        Some(5),
    ),
    (
        "proc p {} {\n    array set a {k {puts clean}}\n    upvar 0 a(k) b\n    set b [gets stdin]\n    eval $a(k)\n}\np\n",
        Some(5),
    ),
    (
        "proc p {} {\n    upvar 0 a b\n    set a(k) [gets stdin]\n    eval $b(k)\n}\np\n",
        Some(4),
    ),
    (
        "proc p {} {\n    array set a {k {puts clean}}\n    upvar 0 a b\n    set b(j) hello\n    eval $a(k)\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    upvar 0 a(k) b\n    set a(k) [gets stdin]\n    eval $b\n}\np\n",
        Some(4),
    ),
    (
        "proc p {} {\n    array set a {k {puts clean}}\n    upvar 0 a(j) b\n    set b [gets stdin]\n    eval $a(k)\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    foreach i {1 2} {\n        eval $x\n        set x [gets stdin]\n    }\n}\np\n",
        Some(4),
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    for {set i 0} {$i < 2} {set x [gets stdin]; incr i} {eval $x}\n}\np\n",
        Some(3),
    ),
    (
        "proc p {} {\n    set x {puts clean}\n    set i 0\n    while {[incr i] < 3} {\n        eval $x\n        set x [gets stdin]\n    }\n}\np\n",
        Some(5),
    ),
    (
        "set x {puts clean}\nforeach i {1 2} {\n    eval $x\n    set x [gets stdin]\n}\n",
        Some(3),
    ),
    (
        "proc upvar args {}\nproc p {} {\n    set x [list puts clean]\n    upvar 0 x y\n    set y [gets stdin]\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x [list puts clean]\n    set z [list puts clean]\n    upvar 0 x a\n    set ignored [catch {error stop; upvar 0 z a}]\n    set a [gets stdin]\n    eval $z\n}\np\n",
        None,
    ),
    (
        "proc p {} {\n    set x [gets stdin]\n    set y [list puts clean]\n    upvar 0 x a\n    eval \"[upvar 0 y a]$a\"\n}\np\n",
        None,
    ),
    (
        "proc p {t} {\n    set x [gets stdin]\n    upvar 0 $t a\n    eval $a\n}\np x\n",
        Some(4),
    ),
    (
        "proc upvar args {return {}}\nproc p {} {\n    set x [list puts clean]\n    set ignored [upvar 0 x a]\n    set a [gets stdin]\n    eval $x\n}\np\n",
        None,
    ),
    (
        "proc p {k} {\n    upvar 0 a b\n    set a(k) {puts clean}\n    set b($k) [gets stdin]\n    eval $a($k)\n}\np k\n",
        Some(5),
    ),
    (
        "proc p {k} {\n    set a(k) {puts clean}\n    upvar 0 a(k) b\n    set b [gets stdin]\n    eval $a($k)\n}\np k\n",
        Some(5),
    ),
    (
        "proc p {k} {\n    set a(k) {puts clean}\n    upvar 0 a(k) b\n    set a($k) [gets stdin]\n    eval $b\n}\np k\n",
        Some(5),
    ),
    (
        "proc p {k} {\n    upvar 0 a($k) b\n    set a(k) [gets stdin]\n    eval $b\n}\np k\n",
        Some(4),
    ),
    (
        "proc p {} {\n    global a\n    set a(k) [gets stdin]\n    eval $::a(k)\n}\np\n",
        Some(4),
    ),
    (
        "set a(k) {puts clean}\nset ::a(k) [gets stdin]\neval $a(k)\n",
        Some(3),
    ),
    (
        "namespace eval nq {}\nset ::nq::x {puts clean}\nset nq::x [gets stdin]\neval $::nq::x\n",
        Some(4),
    ),
    (
        "set x {puts clean}\nset :::x [gets stdin]\neval $x\n",
        Some(3),
    ),
    (
        "namespace eval nq {variable x {puts clean}}\nupvar 0 ::nq::x y\nset y [gets stdin]\neval $nq::x\n",
        Some(4),
    ),
    (
        "proc q {s} {eval $s}\nproc p {} {\n    set x {puts clean}\n    upvar 0 x y\n    set y [gets stdin]\n    q $x\n}\np\n",
        Some(1),
    ),
    (
        "proc p {} {\n    upvar 0 a b\n    upvar 0 a(k) z\n    set b(k) [gets stdin]\n    eval $z\n}\np\n",
        Some(5),
    ),
    (
        "proc p {} {\n    upvar 0 y z\n    upvar 0 x y\n    set x [gets stdin]\n    eval $z\n}\np\n",
        Some(5),
    ),
    (
        "proc p {} {\n    set a(k) [gets stdin]\n    set x $a(k)\n    eval $x\n}\np\n",
        Some(4),
    ),
    (
        "proc p {} {\n    set a(k) [gets stdin]\n    set a(j) {puts clean}\n    set x $a(j)\n    eval $x\n}\np\n",
        None,
    ),
];

/// T100 fires where the input reaches the sink, and only there: past branches
/// and loops that never run (#3156), across a loop's next iteration (#3094),
/// through links of arrays, elements and qualified names (#3158), and past a
/// link that a user's `upvar` makes nothing of, that never runs, or that a
/// later word follows (#3095). tclsh 8.4.20 to 9.1.0 run the input in each
/// warned case and print `clean` in each quiet one.
#[test]
fn diag_reports_t100_only_where_the_input_runs() {
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.1"] {
        for (source, expected) in TAINT_REACH_CASES {
            assert_eq!(
                diag_lines(dialect, source, "T100"),
                expected.into_iter().collect(),
                "{dialect} {source:?}"
            );
        }
    }
}

/// `global` in the frame of a `namespace eval` links nothing. 8.x then reads
/// and writes the global of that name; 9.0 makes a namespace variable (#3157).
#[test]
fn diag_follows_global_in_a_namespace_frame_by_release() {
    let source = "set ::x {puts clean}\nnamespace eval nq {\n    global x\n    set x [gets stdin]\n    eval $::x\n}\n";
    for (dialect, expected) in [
        ("tcl8.4", Some(5)),
        ("tcl8.6", Some(5)),
        ("tcl9.0", None),
        ("tcl9.1", None),
    ] {
        assert_eq!(
            diag_lines(dialect, source, "T100"),
            expected.into_iter().collect(),
            "{dialect}"
        );
    }
}

/// A caller may read a namespace variable a procedure writes, by whichever
/// name (#3221). A dead local store keeps its hint.
#[test]
fn diag_keeps_a_qualified_store_live() {
    for body in [
        "set a::b 3; return",
        "set ::a::b 3; return",
        "set a::b 3; set a::b 4",
        "set a::b(k) 3; return",
    ] {
        let source = format!("namespace eval a {{}}\nproc p {{}} {{{body}}}\np\n");
        assert!(diag_lines("tcl8.6", &source, "W220").is_empty(), "{body}");
    }
    for body in [
        "set a(x::y) 3; set a(x::y) 4; puts $a(x::y)",
        "set b 3; set b 4; puts $b",
    ] {
        let source = format!("proc p {{}} {{{body}}}\np\n");
        assert_eq!(diag_lines("tcl8.6", &source, "W220").len(), 1, "{body}");
    }
}

/// The lines of `source` that `tcl diag` reports `code` on.
fn diag_lines(dialect: &str, source: &str, code: &str) -> std::collections::BTreeSet<u64> {
    diag_positioned_rows(&run_tcl_allow_failure(&[
        "diag",
        "--json",
        "--dialect",
        dialect,
        "--source",
        source,
    ]))
    .iter()
    .filter(|(_, found, _, _)| found == code)
    .map(|(_, _, line, _)| *line)
    .collect()
}

/// A read of a cell another spelling of the same frame wrote carries that
/// write's taint (#2823): an `upvar 0` alias, a `global` link and its `::`
/// spelling, the root-frame `x` and `::x`, and two `upvar`s of one caller
/// cell. A read before the write and a read of an unrelated cell stay clean.
/// A clean overwrite through another spelling clears the taint (#3095).
/// tclsh 8.4.20 to 9.1.0 run the input in every warned case and print `clean`
/// in each quiet one.
#[test]
fn diag_follows_taint_through_a_same_frame_alias() {
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for (source, expected) in SAME_FRAME_ALIAS_CASES {
            if dialect == "tcl8.4" && (source.contains("{*}") || source.contains("namespace upvar"))
            {
                continue;
            }
            let rows = diag_positioned_rows(&run_tcl_allow_failure(&[
                "diag",
                "--json",
                "--dialect",
                dialect,
                "--source",
                source,
            ]));
            let taints: Vec<_> = rows
                .iter()
                .filter(|(_, code, _, _)| code == "T100")
                .map(|(_, _, line, column)| (*line, *column))
                .collect();
            assert_eq!(
                taints,
                expected.into_iter().collect::<Vec<_>>(),
                "{dialect} {source:?}: {rows:?}"
            );
        }
    }
}

/// A read in an opaque `switch` arm that may see the value from before the
/// `switch` keeps that store live (#3080) as a liveness-only use: the guards,
/// conditions and completions that decide whether it can see an unset cell are
/// inside the arm, so W210 is never invented on the collapsed statement.
#[test]
fn diag_orders_reads_in_a_nested_body_of_an_opaque_switch_arm() {
    let arm = |body: &str| {
        format!(
            "proc p {{y c}} {{\n    switch -glob -- $y {{a* {{{body}}} default {{set r 3}}}}\n}}\np ab 1\n"
        )
    };
    let cases = [
        (
            arm("if {$c} {set r 1; puts $r} else {set r 2}"),
            false,
            "8.4",
        ),
        (
            arm("if {$c} {puts $r; set r 1} else {set r 2}"),
            false,
            "8.4",
        ),
        (
            arm("for {set r 1} {$r < 3} {incr r} {}; set r 5"),
            false,
            "8.4",
        ),
        (arm("foreach r {x y} {puts $r}; set r 5"), false, "8.4"),
        (arm("if {[set r 1]} {puts $r}; set r 2"), false, "8.4"),
        // tclsh raises here when `$c` holds, but a skipped condition write is
        // a definition in the plain pipeline too (`proc p {c} {if {$c ||
        // [set r 1]} {puts $r}}` draws no W210), so the arm matches it.
        (arm("if {$c || [set r 1]} {puts $r}; set r 2"), false, "8.4"),
        (
            arm("if {$c || [set r 1]} {}; set r 2; puts $r"),
            false,
            "8.4",
        ),
        (arm("set r 1; return; return $r"), false, "8.4"),
        (arm("set r 1; return; puts $r"), false, "8.4"),
        (arm("if {[info exists r]} {puts $r}; set r 1"), false, "8.4"),
        (
            arm("for {} {$c} {puts $r; set c 0} {set r 1}; set r 2"),
            false,
            "8.4",
        ),
        (
            arm("for {} {$c} {puts $r; set c 0} {if {$c} continue; set r 1}; set r 2"),
            false,
            "8.4",
        ),
        (
            arm("try {error boom} on error r {puts $r}; set r 5"),
            false,
            "8.6",
        ),
    ];
    for dialect in ["8.4", "8.5", "8.6", "9.0", "9.1"] {
        for (source, reported, first) in &cases {
            if dialect < *first {
                continue;
            }
            let messages = diag_messages(&[
                "diag",
                "--json",
                "--dialect",
                &format!("tcl{dialect}"),
                "--source",
                source,
            ]);
            assert_eq!(
                messages.iter().any(|m| m.starts_with("W210 ")),
                *reported,
                "tcl{dialect} {source:?}: {messages:?}"
            );
        }
    }
}

/// #3010 C141: an iRules value one event writes and a later event reads only
/// in an `if` condition is a cross-event flow. `tcl diag` reports no W210,
/// W211 or W220, and `tcl opt --profile full` keeps both writes, as it does
/// when the read is a `log` statement (the control).
#[test]
fn irules_cross_event_read_in_a_branch_condition_3010() {
    let condition = "when CLIENT_ACCEPTED {\n    set mode 1\n}\nwhen SERVER_CONNECTED {\n    if {$mode == 1} { log local0. \"one\" }\n    set mode 2\n}\n";
    let statement = "when CLIENT_ACCEPTED {\n    set mode 1\n}\nwhen SERVER_CONNECTED {\n    log local0. \"mode $mode\"\n    set mode 2\n}\n";
    for source in [condition, statement] {
        let scratch = Scratch::new("cr-3010-c141");
        let path = scratch.write("doc.irul", source);
        let out = run_tcl_allow_failure(&[
            "diag",
            "--dialect",
            "f5-irules",
            path.to_str().expect("utf-8 path"),
            "--json",
        ]);
        let report: serde_json::Value = serde_json::from_slice(&out).expect("diag JSON");
        let codes: Vec<&str> = report[0]["diagnostics"]
            .as_array()
            .expect("diagnostics array")
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            !codes.iter().any(|c| matches!(*c, "W210" | "W211" | "W220")),
            "{source}: {codes:?}"
        );
        let out = String::from_utf8(run_tcl(&[
            "opt",
            "--profile",
            "full",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ]))
        .expect("utf-8 output");
        assert!(
            out.contains("set mode 1") && out.contains("set mode 2"),
            "{source}: {out}"
        );
        assert!(
            !out.contains("O126") && !out.contains("O109"),
            "{source}: {out}"
        );
    }
}

/// A later event's read inside a command substitution or a loop condition is a
/// cross-event flow (#3166): no W210 there, and `tcl opt` keeps the earlier
/// event's write. Without that write, or after one of its own, the reading
/// event is reported as before.
#[test]
fn irules_cross_event_reads_in_every_condition_form_3166() {
    for body in [
        "if {[string match a* $v]} { log local0. one }",
        "if {[llength $v]} { log local0. one }",
        "if {[string length [string trim $v]]} { log local0. one }",
        "if {[expr {$v ? 1 : 0}]} { log local0. one }",
        "if {[class match $v equals dg]} { log local0. one }",
        "if {[HTTP::uri] eq \"/\"} { log local0. a } elseif {[string length $v]} { log local0. b }",
        "if {\"$v\" eq \"1\"} { log local0. one }",
        "if \"$v == 1\" { log local0. one }",
        "switch -- [string tolower $v] { a { log local0. one } }",
        "while {$v < 3} { incr v }",
        "while {[string length $v] < 3} { append v x }",
        "for {} {$v < 3} {incr v} { log local0. one }",
        "foreach e {1 2} { log local0. $v; set v $e }",
    ] {
        let reader = |before: &str| format!("when HTTP_REQUEST {{\n    {before}{body}\n}}\n");
        let flow = format!("when CLIENT_ACCEPTED {{\n    set v 1\n}}\n{}", reader(""));
        let codes = irules_diag_codes(&flow);
        assert!(
            !codes.iter().any(|code| code == "W210"),
            "{flow}: {codes:?}"
        );
        let out = irules_opt(&flow);
        assert!(!out.contains("O126"), "{flow}: {out}");

        let unset = reader("");
        let codes = irules_diag_codes(&unset);
        assert!(
            codes.iter().any(|code| code == "W210"),
            "{unset}: {codes:?}"
        );

        let own = format!(
            "when CLIENT_ACCEPTED {{\n    set v 1\n}}\n{}",
            reader("set v 2; ")
        );
        let out = irules_opt(&own);
        assert!(out.contains("O126"), "{own}: {out}");
    }
}

/// An event that runs for each request reads what the last request left
/// (#3390); one that runs once per connection does not.
#[test]
fn irules_a_store_for_the_next_request_is_kept_3390() {
    let when = |event: &str, body: &str| format!("when {event} {{\n    {body}\n}}\n");
    let seen = "if {[info exists v]} { pool a }";
    for source in [
        when("HTTP_REQUEST", &format!("{seen}; set v 1")),
        when(
            "HTTP_REQUEST",
            "if {![info exists v]} { log local0. first; set v 1 }",
        ),
        when("HTTP_REQUEST", seen) + &when("HTTP_RESPONSE", "set v 1"),
        when("HTTP_REQUEST", "if {[catch {pool $v}]} { reject }") + &when("LB_SELECTED", "set v a"),
        // Another iRule on the virtual server may read it (#3453).
        when("CLIENT_ACCEPTED", &format!("{seen}; set v 1")),
    ] {
        let out = irules_opt(&source);
        assert!(!out.contains("# O"), "{source}: {out}");
        assert!(
            !irules_diag_codes(&source).iter().any(|code| code == "W211"),
            "{source}"
        );
    }
    for source in [
        when("HTTP_REQUEST", "set v 1; set v 2; log local0. $v"),
        when("HTTP_REQUEST", "log local0. hi") + &when("HTTP_RESPONSE", "set v 1"),
    ] {
        let out = irules_opt(&source);
        assert!(
            out.contains("# O109") || out.contains("# O126"),
            "{source}: {out}"
        );
    }
}

/// The body that `after` keeps in a `when` shares the connection's variables,
/// so it may read what the handler, or another one, sets (#3734).
#[test]
fn irules_a_body_kept_by_after_reads_what_a_handler_sets_3734() {
    let when = |event: &str, body: &str| format!("when {event} {{\n    {body}\n}}\n");
    let warns = |source: &str| irules_diag_codes(source).iter().any(|code| code == "W210");
    for kept in [
        "after 9 { log local0. $v }",
        "after 9 -periodic { log local0. $v }",
        "catch {after 9 { log local0. $v }}",
        "if {[HTTP::path] eq {/}} { after 9 { log local0. $v } }",
    ] {
        for source in [
            when("HTTP_REQUEST", &format!("set v a; {kept}; set v b")),
            when("HTTP_REQUEST", &format!("{kept}; set v b")),
            when("CLIENT_ACCEPTED", "set v a") + &when("HTTP_REQUEST", kept),
        ] {
            assert!(!warns(&source), "{source}");
        }
        let never_set = when("CLIENT_ACCEPTED", "set w a") + &when("HTTP_REQUEST", kept);
        assert!(warns(&never_set), "{never_set}");
    }
}

/// A store is kept for a handler that may run after it: one of a later event
/// that fires once, or another of the same event (#3390).
#[test]
fn irules_a_store_a_later_handler_reads_is_kept_3390() {
    let when = |event: &str, body: &str| format!("when {event} {{\n    {body}\n}}\n");
    for source in [
        when("HTTP_REQUEST", "set v 5") + &when("CLIENT_CLOSED", "log local0. $v"),
        when("HTTP_RESPONSE", "set v 5")
            + &when("CLIENT_CLOSED", "if {[info exists v]} { log local0. $v }"),
        when("CLIENT_ACCEPTED priority 100", "set v a")
            + &when("CLIENT_ACCEPTED priority 200", "pool $v"),
        when("HTTP_REQUEST", "set v 1; SSL::renegotiate")
            + &when(
                "CLIENTSSL_HANDSHAKE",
                "if {[info exists v]} { HTTP::release }",
            ),
        when(
            "HTTP_REQUEST",
            "set v 0; if {[catch {after 9 { log local0. $v }}]} { reject }",
        ) + &when("HTTP_RESPONSE", "set v 1"),
        when(
            "CLIENT_ACCEPTED",
            "set v a; catch {after 9 { log local0. $v }}; set v b",
        ),
    ] {
        let out = irules_opt(&source);
        assert!(
            !out.contains("# O109") && !out.contains("# O126"),
            "{source}: {out}"
        );
        let codes = irules_diag_codes(&source);
        assert!(
            !codes.iter().any(|code| code == "W211" || code == "W210"),
            "{source}: {codes:?}"
        );
    }
    // The reader runs first: by event, by priority, or by place in the file.
    for (writer, reader) in [
        ("CLIENT_CLOSED", "CLIENT_ACCEPTED"),
        (
            "CLIENT_ACCEPTED priority 200",
            "CLIENT_ACCEPTED priority 100",
        ),
        ("CLIENT_ACCEPTED priority 501", "CLIENT_ACCEPTED"),
        ("CLIENT_ACCEPTED", "CLIENT_ACCEPTED"),
    ] {
        let source = when(reader, "log local0. $v") + &when(writer, "set v 1");
        assert!(irules_opt(&source).contains("# O126"), "{source}");
        let codes = irules_diag_codes(&source);
        assert!(
            codes.iter().any(|code| code == "W210"),
            "{source}: {codes:?}"
        );
    }
}

/// A script inside a command (`[catch {…}]`), or one `after` leaves to a timer,
/// reads what another event set (#3358).
#[test]
fn irules_nested_and_timer_scripts_read_across_events_3358() {
    let set = "when CLIENT_ACCEPTED {\n    set v a1\n}\n";
    let request = |body: &str| format!("when HTTP_REQUEST {{\n    {body}\n}}\n");
    let unused = |source: &str| {
        let codes = irules_diag_codes(source);
        let flagged = codes.iter().any(|code| code == "W211" || code == "W220");
        assert_eq!(irules_opt(source).contains("O126"), flagged, "{source}");
        flagged
    };
    for body in [
        "if {[catch {pool $v}]} { reject }",
        "if {[catch {HTTP::header insert X $v} err]} { log local0. $err }",
        "while {[catch {pool $v}]} { break }",
        "switch [catch {pool $v}] { 1 { reject } }",
        "if {[catch {pool $v}]} { reject }; set v b; log local0. $v",
        "log local0. [eval {set v}]",
        "after 100 { log local0. $v }",
        "after 100 -periodic { log local0. $v }",
        "if {[catch {after 100 { log local0. $v }}]} { reject }",
    ] {
        assert!(!unused(&format!("{set}{}", request(body))), "{body}");
    }
    for body in [
        "set v a; after 100 { log local0. $v }",
        "after 100 { log local0. $v }; set v b",
    ] {
        assert!(!unused(&request(body)), "{body}");
    }
    for body in [
        "if {[catch {pool other}]} { reject }",
        "set v b; if {[catch {pool $v}]} { reject }",
        "after 100 { log local0. other }",
        "return {$v}",
    ] {
        assert!(unused(&format!("{set}{}", request(body))), "{body}");
    }

    let codes = irules_diag_codes(&request("pool $v"));
    assert!(codes.iter().any(|code| code == "W210"), "{codes:?}");
    let racy = "when CLIENT_ACCEPTED {\n    set static::p x\n}\n";
    let nested = request("if {[catch {pool $static::p}]} { reject }");
    let codes = irules_diag_codes(&format!("{racy}{nested}"));
    assert!(codes.iter().any(|code| code == "IRULE4005"), "{codes:?}");
}

fn irules_opt(source: &str) -> String {
    String::from_utf8(run_tcl(&[
        "opt",
        "--profile",
        "full",
        "--dialect",
        "f5-irules",
        "--source",
        source,
    ]))
    .expect("utf-8 output")
}

fn irules_diag_codes(source: &str) -> Vec<String> {
    let scratch = Scratch::new("irules-codes");
    let path = scratch.write("doc.irul", source);
    let out = run_tcl_allow_failure(&[
        "diag",
        "--dialect",
        "f5-irules",
        path.to_str().expect("utf-8 path"),
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_slice(&out).expect("diag JSON");
    report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter_map(|d| d["code"].as_str().map(str::to_owned))
        .collect()
}

/// #3010 C149: `tcl opt` must not comment out a proc that an event reaches by
/// `call` inside a command substitution in an argument. The `set v [call …]`
/// form is the control, and a proc nothing calls is still reported.
#[test]
fn irules_opt_keeps_a_proc_called_in_an_argument_substitution_3010() {
    let opt = |source: &str| {
        String::from_utf8(run_tcl(&[
            "opt",
            "--profile",
            "full",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ]))
        .expect("utf-8 output")
    };
    for source in [
        "proc echo {a} { return $a }\nwhen HTTP_REQUEST {\n    log local0. [call echo [HTTP::uri]]\n}\n",
        "proc echo {a} { return $a }\nwhen HTTP_REQUEST {\n    set v [call echo [HTTP::uri]]\n    log local0. $v\n}\n",
    ] {
        let out = opt(source);
        assert!(!out.contains("O124"), "{source}: {out}");
    }
    let out =
        opt("proc echo {a} { return $a }\nwhen HTTP_REQUEST {\n    log local0. [HTTP::uri]\n}\n");
    assert!(out.contains("O124"), "uncalled control: {out}");
}

/// `tcl opt` must not comment out a proc called from any word or expression
/// operand an event evaluates (#3167). A braced word runs nothing.
#[test]
fn irules_opt_keeps_a_proc_called_from_any_evaluated_word_3167() {
    let opt = |source: &str| {
        let args = ["opt", "--dialect", "f5-irules", "--source", source];
        String::from_utf8(run_tcl(&args)).expect("utf-8 output")
    };
    let source =
        |body: &str| format!("proc p {{}} {{ return 1 }}\nwhen HTTP_REQUEST {{\n    {body}\n}}\n");
    for body in [
        "switch [call p] { 1 { log local0. a } default { log local0. b } }",
        "switch \"[call p]\" { 1 { log local0. a } }",
        "foreach x [call p] { log local0. $x }",
        "foreach {x y} \"[call p] 2\" { log local0. $x$y }",
        "log local0. $a([call p])",
        "log local0. \"{[call p]}\"",
        "set x \"{[call p]}\"; log local0. $x",
        "set a([call p]) 1",
        "set x [expr {[call p] + 1}]; log local0. $x",
        "set x [expr {$a([call p])}]; log local0. $x",
        "return [expr {$a([call p])}]",
        "if {$a([call p])} { log local0. one }",
        "if {\"[call p]\" eq \"1\"} { log local0. one }",
    ] {
        let source = source(body);
        let out = opt(&source);
        assert!(!out.contains("O124"), "{source}: {out}");
    }
    for body in ["log local0. {[call p]}", "log local0. \"call p\""] {
        let source = source(body);
        let out = opt(&source);
        assert!(out.contains("O124"), "{source}: {out}");
    }
}

/// #3452: a `call` whose procedure name is computed may run any proc of the
/// iRule. A name that is only its text keeps that proc alone.
#[test]
fn irules_opt_keeps_the_procs_a_computed_name_may_run_3452() {
    let unused = |rest: &str| {
        let source = format!(
            "proc r-1 {{n}} {{ log local0. $n }}\nproc s {{n}} {{ log local0. $n }}\n{rest}\n"
        );
        let args = ["opt", "--dialect", "f5-irules", "--source", &source];
        let out = String::from_utf8(run_tcl(&args)).expect("utf-8 output");
        ["r-1", "s"]
            .into_iter()
            .filter(|name| out.contains(&format!("O124  Proc '{name}'")))
            .collect::<Vec<_>>()
    };
    for body in [
        "if {[HTTP::uri] eq \"/a\"} { set q r-1 } else { set q s }; call $q d",
        "set q r-1; call $q d",
        "set q [string range [HTTP::uri] 1 end]; call $q d",
        "set q r-1; call ::$q d",
        "call [HTTP::host] d",
        "log local0. [call [HTTP::host] d]",
        "set q [HTTP::host]; if {[call $q d] eq 1} { log local0. x }",
        "set q [HTTP::host]; if {[HTTP::path] eq \"/\"} { call $q d }",
        "set q [HTTP::host]; catch { call $q d }",
        "set q [HTTP::host]; set x [catch { call $q d }]; log local0. $x",
        "set q [HTTP::host]; foreach x {1 2} { call $q $x }",
        "set q [HTTP::host]; switch [HTTP::path] { /a { call $q d } }",
        "set c call; $c r-1 d",
        "log local0. [$c r-1 d]",
    ] {
        let rest = format!("when HTTP_REQUEST {{\n    {body}\n}}");
        assert_eq!(unused(&rest), [""; 0], "{rest}");
    }
    let through = "proc go {q} { call $q d }\nwhen HTTP_REQUEST { call go s }";
    assert_eq!(unused(through), [""; 0], "{through}");
    let uncalled = "proc go {q} { call $q d }\nwhen HTTP_REQUEST { call s d }";
    assert_eq!(unused(uncalled), ["r-1"], "{uncalled}");
    for (body, expected) in [
        ("call r-1 d", vec!["s"]),
        ("call {r-1} d", vec!["s"]),
        ("log local0. [call \"r-1\" $d]", vec!["s"]),
        ("call lib::r d", vec!["r-1", "s"]),
    ] {
        let rest = format!("when HTTP_REQUEST {{\n    {body}\n}}");
        assert_eq!(unused(&rest), expected, "{rest}");
    }
}

/// #2996: `tcl opt` must keep a store that a quoted `if` script reads, under
/// each release's bare-name rule. tclsh 8.4.20-9.1.0 print `3` for the
/// colon-run program, and 8.4.20 prints `3تغير` for the Arabic one (its name
/// test reads the decoded low byte, so `م` continues the name and `ت` ends
/// it). Before the fix O126 deleted both stores and the output raised
/// `can't read`. From 8.5 the Arabic `$` is literal text, so O126 is right.
#[test]
fn opt_keeps_a_store_read_by_a_colon_run_or_tcl84_name_2996() {
    let colon_run = "namespace eval a {}\nproc p {} {set a:::b 3; if 1 \"puts \\$a:::b\"}\np\n";
    let arabic = "proc p {} {set \u{645} 3; if 1 \"puts \\$\u{645}\u{62a}\"}\np\n";
    let opt = |dialect: &str, source: &str| {
        String::from_utf8(run_tcl(&["opt", "--dialect", dialect, "--source", source]))
            .expect("utf-8 output")
    };
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let out = opt(dialect, colon_run);
        assert!(
            out.contains("set a:::b 3") && !out.contains("O126"),
            "{dialect}: {out}"
        );
    }
    let out = opt("tcl8.4", arabic);
    assert!(
        out.contains("set \u{645} 3") && !out.contains("O126"),
        "tcl8.4: {out}"
    );
    let out = opt("tcl8.6", arabic);
    assert!(out.contains("O126"), "tcl8.6 control: {out}");
}

/// #2954 C154 and C155: `tcl diag` must not report W230 for a `[lindex]` in a
/// braced word (tclsh prints the text) or for one that reads an index an
/// earlier word of the same command has just written (tclsh prints `0 a`).
/// The whole-word read after the loop is the control.
#[test]
fn diag_interval_w230_reads_only_substituted_words_in_order_2954() {
    let head = "set l {a b c}\nfor {set i 0} {$i < 5} {incr i} {}\n";
    let w230 = |dialect: &str, source: &str| -> usize {
        let scratch = Scratch::new("cr-2954");
        let path = scratch.write("w.tcl", source);
        let out = run_tcl_allow_failure(&[
            "diag",
            "--dialect",
            dialect,
            path.to_str().expect("utf-8 path"),
            "--json",
        ]);
        let report: serde_json::Value = serde_json::from_slice(&out).expect("diag JSON");
        report[0]["diagnostics"]
            .as_array()
            .expect("diagnostics array")
            .iter()
            .filter(|d| d["code"] == "W230")
            .count()
    };
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for tail in [
            "puts {[lindex $l $i]}\n",
            "lappend out [set i 0] [lindex $l $i]\nputs $out\n",
        ] {
            assert_eq!(
                w230(dialect, &format!("{head}{tail}")),
                0,
                "{dialect} {tail}"
            );
        }
        assert_eq!(
            w230(dialect, &format!("{head}puts [lindex $l $i]\n")),
            1,
            "{dialect} control"
        );
    }
}

/// A call that may leave the loop keeps a store alive, but a read after it is
/// not reported as unset (#3371).
#[test]
fn a_possible_jump_reports_no_unset_variable() {
    let set_up = "proc rd {ch} {set c [catch {gets $ch} l]; return -code $c $l}\n";
    for body in [
        "foreach x {a b} {set line [rd $f]; lappend r $line}; return $line$r",
        "while 1 {set line [rd $f]; if {$line eq {}} break}; return $line",
        "for {set i 0} {$i < 3} {incr i} {set line [rd $f]}; return $line",
        "foreach x $f {set line [rd $f]}; if {$line < 3} {set line 4}; return $line",
        "foreach x $f {lappend r [uplevel 1 $x]}; return $r",
        "for {set i 0} {$i < $f} {incr i} {set r $i; uplevel 1 $f}; return $r",
        "foreach x $f {foreach y $x {set r [uplevel 1 $y]}}; return $r",
        "foreach i {1 2} {set n 1; try {try {set r [break]} finally {set m $n}} finally {puts $m}}",
    ] {
        let source = format!("{set_up}proc main {{f}} {{{body}}}\n");
        let found = run_tcl_allow_failure(&["diag", "--source", &source]);
        let found = String::from_utf8_lossy(&found);
        assert!(!found.contains("W210"), "{source}\n{found}");
    }
    // A pass that may not store still leaves the variable unset.
    let source = "proc main {f} {foreach x $f {if {$x} {set r [uplevel 1 $x]}}; return $r}\n";
    let found = run_tcl_allow_failure(&["diag", "--source", source]);
    let found = String::from_utf8_lossy(&found);
    assert!(found.contains("W210"), "{source}\n{found}");
}

/// `-dict` takes the place of the name and value words of `set_property` and
/// `add_hw_probe_enum`, and of the objects of `apply_bd_automation` (UG835).
/// The calls are the guide's own (#3546).
#[test]
fn a_vivado_dict_option_replaces_positional_words_3546() {
    let missing = |call: &str| {
        let out = run_tcl_allow_failure(&[
            "diag",
            "--json",
            "--dialect",
            "xilinx-eda-tcl",
            "--source",
            call,
        ]);
        String::from_utf8_lossy(&out).contains("\"E002\"")
    };
    for call in [
        "set_property -dict \"POST_CRC enable POST_CRC_ACTION correct_and_continue\" [current_design]",
        "set_property -dict {PACKAGE_PIN W5 IOSTANDARD LVCMOS33} [get_ports clk]",
        "set_property -quiet -dict {PACKAGE_PIN W5} [get_ports clk]",
        "set_property internal_vref {0.75} [get_iobanks 0]",
        "add_hw_probe_enum -dict {ZERO eq5'h00 RED eq5'h12} [get_hw_probes op1]",
        "add_hw_probe_enum -no_gui_update -dict {ZERO eq5'h00} [get_hw_probes op1]",
        "apply_bd_automation -rule xilinx.com:bd_rule:board -dict {/net1 {WIDTH 32}}",
    ] {
        assert!(!missing(call), "{call}");
    }
    for call in [
        "set_property -dict {PACKAGE_PIN W5}",
        "set_property PACKAGE_PIN [get_ports clk]",
        "set_property -quiet PACKAGE_PIN W5",
        "add_hw_probe_enum -dict {ZERO eq5'h00}",
        "add_hw_probe_enum ZERO [get_hw_probes op1]",
        "apply_bd_automation -rule xilinx.com:bd_rule:board",
    ] {
        assert!(missing(call), "{call}");
    }
}

/// #3192: procedures that one word defines are listed in one order.
#[test]
fn symbols_of_one_computed_name_have_a_stable_order_3192() {
    let source = "foreach n {q w e r t y u i} {proc fmt_$n {} {}}\n";
    let list = || String::from_utf8(run_tcl(&["symbols", "--source", source])).expect("utf-8");
    let first = list();
    let names: Vec<_> = first
        .lines()
        .filter(|line| line.starts_with("function"))
        .collect();
    assert_eq!(names.len(), 8, "{first}");
    assert!(names.is_sorted(), "{first}");
    assert_eq!(list(), first);
}

/// #3498: BIG-IP 21.1.0.4 refuses `proc p {n}{…}` at the top of a rule posted
/// to iControl REST. A `${name}` or `\}` word does not end at its brace.
#[test]
fn minify_keeps_the_space_big_ip_needs_between_braces_3498() {
    let source = "proc p {n} { return $n }\nwhen HTTP_REQUEST {\n    if {$x} {log local0. [call p 1]}\n    log local0. [list ${a-b} {x y}][list a\\} {x y}]\n}\n";
    for tier in [&[][..], &["--compact"], &["--aggressive"]] {
        let args = [
            &["minify", "--dialect", "f5-irules", "--source", source],
            tier,
        ]
        .concat();
        let out = String::from_utf8(run_tcl(&args)).expect("utf-8 output");
        assert!(out.contains("} {return $"), "{out}");
        assert!(out.contains("if {$x}{log "), "{out}");
        assert!(out.contains("[list ${a-b} {x y}]"), "{out}");
        assert!(out.contains("[list a\\} {x y}]"), "{out}");
    }
}

/// #3490: BIG-IP 21.1.0.4 refuses these words shortened, or reads them as
/// something else, so every tier of `tcl minify` writes them whole. The words
/// it does take shortened stay short.
#[test]
fn minify_keeps_the_irule_words_big_ip_compares_whole_3490() {
    let minify = |tier: &[&str], body: &str| {
        let source = format!("when HTTP_REQUEST {{\n    {body}\n}}\n");
        let args = [
            &["minify", "--dialect", "f5-irules", "--source", &source],
            tier,
        ]
        .concat();
        String::from_utf8(run_tcl(&args)).expect("utf-8 output")
    };
    let tiers: [&[&str]; 3] = [&[], &["--compact"], &["--aggressive"]];
    for body in [
        "class match -value -- a equals dg",
        "class lookup a dg",
        "class search -value dg equals a",
        "class size dg",
        "class exists dg",
        "class startsearch dg",
        "HTTP::header exists a",
        "HTTP::header names",
        "HTTP::header count",
        "HTTP::header replace a b",
        "HTTP::header remove a",
        "HTTP::cookie exists a",
        "HTTP::cookie value a",
        "HTTP::cookie names",
        "HTTP::uri -normalized",
        "HTTP::path -normalized",
        "HTTP::query -normalized",
        "HTTP::respond 200 -version 1.1 content x noserver",
        "LB::status pool p",
        "trace vinfo s",
        "lsearch -exact {a b} a",
        "lsearch -glob {a b} a",
        "lsearch -regexp {a b} a",
        "log -noname local0. x",
        "connect -timeout 100 -idle 30 -status st 192.0.2.1:80",
        "send -timeout 100 -status st abc x",
        "recv -timeout 100 -status st 10 abc",
    ] {
        for tier in tiers {
            let out = minify(tier, body);
            assert!(out.contains(body), "{tier:?} {body}: {out}");
        }
    }
    for (body, short) in [
        ("string length abc", "string le abc"),
        ("info exists s", "info ex s"),
        ("clock seconds", "clock se"),
        ("array names a", "array na a"),
        ("table lookup k", "table lo k"),
        ("SSL::cipher name", "SSL::cipher n"),
    ] {
        for tier in tiers {
            let out = minify(tier, body);
            assert!(out.contains(short), "{tier:?} {body}: {out}");
        }
    }
    let out = minify(&["--aggressive"], "lsort -integer {2 1}");
    assert!(out.contains("lsort -int "), "{out}");
}
