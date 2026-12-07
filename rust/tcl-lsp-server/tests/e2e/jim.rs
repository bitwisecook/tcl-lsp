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

//! Environment selection end to end over LSP: a Jim Tcl document reaches the
//! `jim` environment through its language id, a shebang line, a directive
//! alias or configuration; the environment's own commands and `proc` form draw no false
//! diagnostics while the same text under Tcl 8.6 does; and the dialect list and
//! the effective config describe the environments the registry holds.

use std::collections::BTreeSet;
use std::time::Duration;

use serde_json::{Value, json};

use crate::common::{Lsp, scaled_timeout, unique_uri};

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

/// LSP `DiagnosticSeverity.Hint`.
const SEVERITY_HINT: i64 = 4;

/// The hints the Jim program may draw: a variable or parameter nothing reads
/// (`W211`, `W214`, `W220`), and `catch` with no result variable (`W302`).
const ALLOWED_HINTS: &[&str] = &["W211", "W214", "W220", "W302"];

fn code_of(diagnostic: &Value) -> &str {
    diagnostic["code"].as_str().unwrap_or_default()
}

fn codes(diagnostics: &[Value]) -> BTreeSet<&str> {
    diagnostics.iter().map(code_of).collect()
}

/// The text `diagnostic` covers, cut from the single-line-per-command `source`.
fn covered_text<'a>(source: &'a str, diagnostic: &Value) -> &'a str {
    let line = usize::try_from(diagnostic["range"]["start"]["line"].as_u64().unwrap()).unwrap();
    let start =
        usize::try_from(diagnostic["range"]["start"]["character"].as_u64().unwrap()).unwrap();
    let end_line = usize::try_from(diagnostic["range"]["end"]["line"].as_u64().unwrap()).unwrap();
    let end = usize::try_from(diagnostic["range"]["end"]["character"].as_u64().unwrap()).unwrap();
    let text = source.lines().nth(line).unwrap_or_default();
    if end_line == line {
        text.get(start..end).unwrap_or_default()
    } else {
        text.get(start..).unwrap_or_default()
    }
}

/// The resolved environment `uri` is analysed under.
fn environment_of(lsp: &mut Lsp, uri: &str) -> Value {
    let cfg = lsp.effective_config(uri);
    json!({
        "dialect_id": cfg["dialect_id"],
        "dialect_kind": cfg["dialect_kind"],
        "dialect_display_name": cfg["dialect_display_name"],
    })
}

fn jim_environment() -> Value {
    json!({
        "dialect_id": "jim",
        "dialect_kind": "language",
        "dialect_display_name": "Jim Tcl",
    })
}

#[test]
fn a_tcl_jim_document_is_analysed_as_jim() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready_lang(&uri, "puts hello\n", "tcl-jim");
    assert_eq!(environment_of(&mut lsp, &uri), jim_environment());
}

#[test]
fn a_jimsh_shebang_selects_jim_for_a_plain_tcl_document() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready_lang(&uri, "#!/usr/bin/env jimsh\nputs hello\n", "tcl");
    assert_eq!(environment_of(&mut lsp, &uri), jim_environment());
}

#[test]
fn a_dialect_directive_alias_selects_jim_for_a_plain_tcl_document() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready_lang(&uri, "# tcl-dialect: jimsh\nputs hello\n", "tcl");
    assert_eq!(environment_of(&mut lsp, &uri), jim_environment());
}

#[test]
fn workspace_configuration_switches_an_open_document_to_jim() {
    let mut lsp = Lsp::with_config(json!({ "dialect": "tcl8.6" }));
    let uri = unique_uri("tcl");
    let diagnostics = lsp.open_ready(&uri, JIM_PROGRAM);
    assert!(codes(&diagnostics).contains("E003"), "{diagnostics:#?}");

    lsp.apply_configuration_settle(json!({ "dialect": "jimtcl" }), &uri, |cfg| {
        cfg["dialect_id"] == "jim"
    });
    assert_eq!(environment_of(&mut lsp, &uri), jim_environment());
    lsp.await_diagnostics_settled(&uri, Duration::from_secs(30), |published| {
        !codes(published).contains("E003") && !codes(published).contains("W123")
    });
}

#[test]
fn project_configuration_selects_jim_for_a_plain_tcl_document() {
    let root = std::env::temp_dir().join(format!("tcl-lsp-e2e-jim-project-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create Jim project");
    std::fs::write(root.join(".tcl-lsp.ini"), "[project]\ndialect = jim\n")
        .expect("write project configuration");
    let file = root.join("test.tcl");
    std::fs::write(&file, JIM_PROGRAM).expect("write Jim script");

    let mut lsp = Lsp::at_workspace_root(&root);
    let uri = format!("file://{}", file.display());
    let diagnostics = lsp.open_ready(&uri, JIM_PROGRAM);
    assert_eq!(environment_of(&mut lsp, &uri), jim_environment());
    assert!(!codes(&diagnostics).contains("E003"), "{diagnostics:#?}");
    drop(lsp);
    std::fs::remove_dir_all(&root).expect("remove Jim project");
}

/// A malformed list still binds `a b` in Jim. Moving this foreach out of
/// `loop` leaks that variable into the caller, so the Jim-profile code action
/// must refuse it. The project config exercises the ordinary `languageId: tcl`
/// route rather than relying on a shebang or a Jim editor id.
#[test]
fn project_jim_disables_inline_for_a_lenient_foreach_varlist() {
    const SOURCE: &str = concat!(
        "proc loop {} {\n",
        "    foreach {\"a b} {1 2} {}\n",
        "}\n",
        "loop\n",
        "puts [list [info exists {a b}] [info exists a] [info exists b]]\n",
    );
    let root = std::env::temp_dir().join(format!("tcl-lsp-e2e-jim-inline-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create Jim project");
    std::fs::write(root.join(".tcl-lsp.ini"), "[project]\ndialect = jim\n")
        .expect("write project configuration");
    let file = root.join("test.tcl");
    std::fs::write(&file, SOURCE).expect("write Jim script");

    let mut lsp = Lsp::at_workspace_root(&root);
    let uri = format!("file://{}", file.display());
    lsp.open_ready(&uri, SOURCE);
    assert_eq!(environment_of(&mut lsp, &uri), jim_environment());
    let actions = lsp.code_actions(
        &uri,
        json!({
            "start": {"line": 3, "character": 0},
            "end": {"line": 3, "character": 4},
        }),
        json!([]),
    );
    let inline = actions
        .as_array()
        .expect("code actions array")
        .iter()
        .find(|action| action["title"] == "Inline proc 'loop'")
        .unwrap_or_else(|| panic!("inline action missing: {actions:#?}"));
    let reason = inline["disabled"]["reason"]
        .as_str()
        .unwrap_or_else(|| panic!("expected a disabled inline action: {inline:#?}"));
    assert!(
        reason.contains("foreach") && reason.contains("binds"),
        "{reason}"
    );
    drop(lsp);
    std::fs::remove_dir_all(&root).expect("remove Jim project");
}

/// A failed list conversion carries the procedure frame in C Tcl's error
/// stack. Inlining would remove that frame even though both programs error.
#[test]
fn tcl86_disables_inline_for_an_invalid_foreach_varlist() {
    let source = "proc loop {} {foreach {\"a b} {1 2} {}}\nloop\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready_lang(&uri, source, "tcl8.6");
    let inline = inline_action_at_call(&mut lsp, &uri, "loop");
    let reason = inline["disabled"]["reason"]
        .as_str()
        .unwrap_or_else(|| panic!("expected a disabled inline action: {inline:#?}"));
    assert!(
        reason.contains("foreach") && reason.contains("variable list is invalid"),
        "{reason}"
    );
}

/// A valid single-command procedure remains available and substitutes its
/// parameter in the replacement. Both reference Tcl releases print hello Tcl.
#[test]
fn tcl86_keeps_inline_available_for_a_valid_single_command() {
    let source = "proc greet {who} {puts \"hello $who\"}\ngreet Tcl\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready_lang(&uri, source, "tcl8.6");
    let inline = inline_action_at_call(&mut lsp, &uri, "greet");
    assert!(inline.get("disabled").is_none(), "{inline:#?}");
    let edit = inline["edit"]["changes"][&uri][0]["newText"]
        .as_str()
        .unwrap_or_else(|| panic!("expected a replacement edit: {inline:#?}"));
    assert_eq!(edit, "puts \"hello Tcl\"");
}

fn inline_action_at_call(lsp: &mut Lsp, uri: &str, name: &str) -> serde_json::Value {
    let actions = lsp.code_actions(
        uri,
        json!({
            "start": {"line": 1, "character": 0},
            "end": {"line": 1, "character": 4},
        }),
        json!([]),
    );
    let title = format!("Inline proc '{name}'");
    actions
        .as_array()
        .expect("code actions array")
        .iter()
        .find(|action| action["title"] == title)
        .unwrap_or_else(|| panic!("inline action missing: {actions:#?}"))
        .clone()
}

/// A plain Tcl document with no shebang or directive is not taken for Jim.
#[test]
fn a_plain_tcl_document_is_not_analysed_as_jim() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready_lang(&uri, "puts hello\n", "tcl");
    let environment = environment_of(&mut lsp, &uri);
    assert_ne!(environment["dialect_id"], json!("jim"), "{environment}");
}

/// Jim's own commands, the `proc` form with a static-variable list and `class`
/// with its two-word method definitions draw nothing worse than hints: the
/// style hint on `catch` with no result variable and hints about variables
/// nothing reads.
///
/// The server loads its bundled packs, which carry Jim's own commands, after
/// it starts, and republishes the open documents once they are loaded; the
/// test waits for that publish.
#[test]
fn the_jim_program_draws_only_hints_as_a_tcl_jim_document() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready_lang(&uri, JIM_PROGRAM, "tcl-jim");
    let diagnostics = lsp.await_diagnostics_settled(&uri, Duration::from_secs(30), |published| {
        !codes(published).contains("E003") && !codes(published).contains("W123")
    });
    let present = codes(&diagnostics);
    for code in ["E003", "W002", "W123", "W210"] {
        assert!(!present.contains(code), "{code} reported: {diagnostics:#?}");
    }
    for diagnostic in &diagnostics {
        assert_eq!(
            diagnostic["severity"],
            json!(SEVERITY_HINT),
            "only hints are drawn: {diagnostic}"
        );
        assert!(
            ALLOWED_HINTS.contains(&code_of(diagnostic)),
            "{} is not an unused-variable hint or the `catch` style hint: {diagnostics:#?}",
            code_of(diagnostic)
        );
    }
}

/// Whether the server has logged a message containing `needle`.
fn logged(lsp: &Lsp, needle: &str) -> bool {
    lsp.notifications().iter().any(|note| {
        note["method"] == "window/logMessage"
            && note["params"]["message"]
                .as_str()
                .is_some_and(|message| message.contains(needle))
    })
}

/// The first diagnostics a `tcl-jim` document is published with are already
/// right: Jim's own commands and `proc` form are part of the surface the
/// server starts from, not something a later pack reload supplies.
///
/// The startup pack reload is held on its snapshot, so no pack set is
/// published while the document is opened and analysed, and the test reads the
/// first publish rather than the settled one.
#[test]
fn the_first_publish_for_a_tcl_jim_document_needs_no_pack_reload() {
    let hold = scaled_timeout(Duration::from_secs(5))
        .as_millis()
        .to_string();
    let mut lsp = Lsp::tcl_with_env(&[("TCL_LSP_TEST_STARTUP_RELOAD_HOLD_MS", hold.as_str())]);
    let uri = unique_uri("tcl");
    lsp.open_document_lang(&uri, JIM_PROGRAM, "tcl-jim", 1);
    let first = lsp.await_first_diagnostics(&uri, Duration::from_secs(30));
    assert!(
        !logged(&lsp, "pack(s)"),
        "the start-up reload published before the first diagnostics arrived, \
         so this run proves nothing: {first:#?}"
    );
    let present = codes(&first);
    for code in ["E003", "W002", "W123", "W210"] {
        assert!(!present.contains(code), "{code} reported: {first:#?}");
    }
}

/// The same text under Tcl 8.6 has a four-word `proc` and commands that are
/// Jim's, disabled in a Tcl document.
#[test]
fn the_jim_program_draws_arity_errors_and_disabled_commands_as_a_tcl86_document() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diagnostics = lsp.open_ready_lang(&uri, JIM_PROGRAM, "tcl86");
    assert_eq!(
        environment_of(&mut lsp, &uri)["dialect_id"],
        json!("tcl8.6"),
        "{diagnostics:#?}"
    );

    let arity: Vec<&Value> = diagnostics
        .iter()
        .filter(|d| code_of(d) == "E003")
        .collect();
    assert!(
        arity
            .iter()
            .any(|d| d["range"]["start"]["line"] == json!(1)),
        "the four-word `proc` on line 2 is an arity error: {diagnostics:#?}"
    );

    let disabled: BTreeSet<&str> = diagnostics
        .iter()
        .filter(|d| code_of(d) == "W002")
        .map(|d| covered_text(JIM_PROGRAM, d))
        .collect();
    for command in ["loop", "sleep"] {
        assert!(
            disabled.contains(command),
            "`{command}` is disabled under Tcl 8.6: {disabled:?} in {diagnostics:#?}"
        );
    }
}

#[test]
fn list_dialects_offers_jim_tk_and_the_tool_shells_with_their_kinds() {
    let mut lsp = Lsp::tcl();
    let listed = lsp.execute_command("tcl-lsp.listDialects", json!([]));
    let entries = listed.as_array().expect("listDialects answers an array");
    let entry = |name: &str| {
        entries
            .iter()
            .find(|entry| entry["name"] == name)
            .unwrap_or_else(|| panic!("`{name}` is not listed: {listed}"))
    };

    assert_eq!(entry("jim")["kind"], json!("language"));
    assert_eq!(entry("tk")["kind"], json!("packages"));
    let vivado = entry("xilinx-eda-tcl");
    assert_eq!(vivado["kind"], json!("packages"));
    assert_eq!(
        vivado["description"],
        json!("Xilinx Vivado \u{2014} Tcl 8.5 + vivado, sdc, upf")
    );
}

/// The listing is the selectable set: every entry names a distinct environment
/// and the lenient fallback is not one of them.
#[test]
fn list_dialects_names_each_selectable_environment_once() {
    let mut lsp = Lsp::tcl();
    let listed = lsp.execute_command("tcl-lsp.listDialects", json!([]));
    let names: Vec<&str> = listed
        .as_array()
        .expect("listDialects answers an array")
        .iter()
        .filter_map(|entry| entry["name"].as_str())
        .collect();
    let distinct: BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(distinct.len(), names.len(), "{names:?}");
    let selectable: Vec<&str> = tcl_dialect::model::EnvironmentRegistry::compiled_selectable()
        .iter()
        .map(|definition| definition.id.as_str())
        .collect();
    assert_eq!(names, selectable);
    assert!(!distinct.contains("tcl"), "{names:?}");
}

/// A Vivado constraints file is a Tcl release plus the tool's packages, from the
/// bundled pack.
#[test]
fn an_xdc_document_is_analysed_as_the_vivado_tool_shell() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("xdc");
    lsp.open_ready_lang(&uri, "create_clock -period 10 [get_ports clk]\n", "tcl");
    let cfg = lsp.effective_config(&uri);
    assert_eq!(cfg["dialect_id"], json!("xilinx-eda-tcl"), "{cfg}");
    assert_eq!(cfg["dialect_kind"], json!("packages"), "{cfg}");
    assert_eq!(cfg["dialect_provenance"], json!("bundled-pack"), "{cfg}");
}
