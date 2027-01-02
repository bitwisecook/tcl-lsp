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

//! Code actions for the Tcl dialect, end-to-end against the packaged server.
//! The realistic flow drives diagnostics back into the `codeAction` context —
//! exactly what an editor does — so quick-fix offers are exercised against real
//! (or, where a specific range matters, fabricated) diagnostics.
//!
//! The F5 iRules-only code actions (collect-bootstrap, the IRULE3001/3002
//! wrap-with-encode taint fixes, profile headers) run against the dedicated
//! iRules server in `irules.rs`. T102 (tainted data in option position) is
//! dialect-general — not an iRules-specific check — so its `--`-insertion
//! fix is exercised here against the plain `tcl` dialect.

use crate::common::helpers::{action_edits, apply_edit, assert_fix_applies};
use crate::common::{Lsp, unique_uri};

use serde_json::{Value, json};

// Local helpers.

/// An LSP `Range` from `(line, char)` tuples.
fn range(start: (u32, u32), end: (u32, u32)) -> Value {
    json!({
        "start": { "line": start.0, "character": start.1 },
        "end": { "line": end.0, "character": end.1 },
    })
}

/// Request code actions with an explicit `only` filter (the harness's
/// `code_actions` has no `only` parameter, so build the request directly).
fn code_actions_only(lsp: &mut Lsp, uri: &str, rng: Value, diags: Value, only: &[&str]) -> Value {
    let mut params = json!({ "textDocument": { "uri": uri }, "context": { "only": only } });
    params["range"] = rng;
    params["context"]["diagnostics"] = diags;
    lsp.request("textDocument/codeAction", params)
}

/// Every `newText` in a code-action list's workspace edits (`_new_texts`).
fn new_texts(actions: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let empty = Vec::new();
    for action in actions.as_array().unwrap_or(&empty) {
        let edit = action.get("edit").cloned().unwrap_or(Value::Null);
        if let Some(changes) = edit.get("changes").and_then(Value::as_object) {
            for edits in changes.values() {
                for e in edits.as_array().unwrap_or(&empty) {
                    if let Some(t) = e.get("newText").and_then(Value::as_str) {
                        out.push(t.to_owned());
                    }
                }
            }
        }
        if let Some(doc_changes) = edit.get("documentChanges").and_then(Value::as_array) {
            for change in doc_changes {
                for e in change
                    .get("edits")
                    .and_then(Value::as_array)
                    .unwrap_or(&empty)
                {
                    if let Some(t) = e.get("newText").and_then(Value::as_str) {
                        out.push(t.to_owned());
                    }
                }
            }
        }
    }
    out
}

/// The `range` of the first workspace edit found on `action` — checks
/// `edit.changes` first, then `edit.documentChanges`, same dual path as
/// [`new_texts`].
fn first_edit_range(action: &Value) -> Value {
    let edit = action.get("edit").cloned().unwrap_or(Value::Null);
    if let Some(r) = edit
        .get("changes")
        .and_then(Value::as_object)
        .and_then(|m| m.values().next())
        .and_then(Value::as_array)
        .and_then(|edits| edits.first())
        .map(|e| e["range"].clone())
    {
        return r;
    }
    edit.get("documentChanges")
        .and_then(Value::as_array)
        .and_then(|dc| dc.first())
        .and_then(|change| change.get("edits"))
        .and_then(Value::as_array)
        .and_then(|edits| edits.first())
        .map(|e| e["range"].clone())
        .expect("action carries a workspace edit")
}

/// The `title` of every action (`_titles`).
fn titles(actions: &Value) -> Vec<String> {
    actions.as_array().map_or_default(|a| {
        a.iter()
            .map(|x| {
                x.get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            })
            .collect()
    })
}

/// The `title` of a single action.
fn action_title(action: &Value) -> &str {
    action.get("title").and_then(Value::as_str).unwrap_or("")
}

/// Actions whose `kind` starts with `kind_prefix` (`_kinds`).
fn kinds(actions: &Value, kind_prefix: &str) -> Vec<Value> {
    actions.as_array().map_or_default(|a| {
        a.iter()
            .filter(|x| {
                x.get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .starts_with(kind_prefix)
            })
            .cloned()
            .collect()
    })
}

/// A synthetic diagnostic.
fn diag(code: &str, message: &str, start: (u32, u32), end: (u32, u32)) -> Value {
    json!({
        "range": {
            "start": { "line": start.0, "character": start.1 },
            "end": { "line": end.0, "character": end.1 },
        },
        "code": code,
        "message": message,
        "source": "tcl-lsp",
    })
}

/// Diagnostics from `diags` carrying `code`.
fn with_code(diags: &[Value], code: &str) -> Vec<Value> {
    diags
        .iter()
        .filter(|d| d.get("code").and_then(Value::as_str) == Some(code))
        .cloned()
        .collect()
}

#[test]
fn test_w100_offers_brace_wrap() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if $a {puts x}\n");
    let w100 = with_code(&diags, "W100");
    assert!(
        !w100.is_empty(),
        "expected a W100 diagnostic to drive the quick fix"
    );
    let actions = lsp.code_actions(&uri, range((0, 0), (0, 14)), json!(w100));
    assert!(
        titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("brace"))
    );
    assert!(new_texts(&actions).iter().any(|nt| nt.contains("{$a}")));
}

#[test]
fn test_w003_offers_lsearch_fix_for_in() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl8.4\nexpr {2 in {1 2 3}}\n");
    let w003 = with_code(&diags, "W003");
    assert_eq!(w003.len(), 1, "{diags:?}");
    let actions = lsp.code_actions(&uri, range((1, 0), (1, 19)), json!(w003));
    assert!(
        new_texts(&actions)
            .iter()
            .any(|nt| nt == "([lsearch -exact {1 2 3} 2] >= 0)"),
        "{actions:?}"
    );
}

#[test]
fn test_w003_offers_string_compare_fix_for_lt() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl8.4\nif {$x lt $y} { puts hi }\n");
    let w003 = with_code(&diags, "W003");
    assert_eq!(w003.len(), 1, "{diags:?}");
    let actions = lsp.code_actions(&uri, range((1, 0), (1, 26)), json!(w003));
    assert!(
        new_texts(&actions)
            .iter()
            .any(|nt| nt == "([string compare $x $y] < 0)"),
        "{actions:?}"
    );
}

#[test]
fn test_w003_no_fix_when_operator_nested_in_larger_expression() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl8.4\nif {$a in $b && $c} { puts hi }\n",
    );
    let w003 = with_code(&diags, "W003");
    assert_eq!(w003.len(), 1, "{diags:?}");
    let actions = lsp.code_actions(&uri, range((1, 0), (1, 32)), json!(w003));
    assert!(
        new_texts(&actions).iter().all(|nt| !nt.contains("lsearch")),
        "a nested occurrence must not offer the lsearch rewrite: {actions:?}"
    );
}

/// The W302 quick-fix actions the server offers for `source`.
///
/// The cursor sits on the `catch` keyword — where the diagnostic anchors and
/// where an editor's lightbulb is invoked — which is precisely the position
/// the broken anchor derived its (wrong) insertion point from.
fn w302_actions(lsp: &mut Lsp, uri: &str, source: &str) -> Value {
    let diags = lsp.open_ready(uri, source);
    let w302 = with_code(&diags, "W302");
    assert!(!w302.is_empty(), "expected a W302 diagnostic: {diags:?}");
    code_actions_only(lsp, uri, range((0, 0), (0, 4)), json!(w302), &["quickfix"])
}

#[test]
fn test_w302_result_capture_action_applies_after_the_body() {
    // The action must insert the right text at the right place — inserting
    // it wrongly would produce `catch result {error oops}`, and C Tcl would
    // then evaluate the script `result` (completion code 1, `invalid
    // command name "result"`) and store it in a variable named `error
    // oops`. Asserting the *applied document* is what catches that;
    // checking only the inserted string and that the range was zero-width
    // would not.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "catch {error oops}\n";
    let actions = w302_actions(&mut lsp, &uri, source);
    assert_fix_applies(
        &actions,
        source,
        "Add catch result variable(s)",
        "catch {error oops} result\n",
    );
    assert_fix_applies(
        &actions,
        source,
        "Add catch result + options variable(s)",
        "catch {error oops} result options\n",
    );
}

#[test]
fn test_w302_result_capture_action_applies_after_a_multiline_body() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "catch {\n    error oops\n}\n";
    let actions = w302_actions(&mut lsp, &uri, source);
    assert_fix_applies(
        &actions,
        source,
        "Add catch result variable(s)",
        "catch {\n    error oops\n} result\n",
    );
}

#[test]
fn test_w302_result_capture_action_keeps_a_trailing_comment() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "catch {error oops} ;# best effort\n";
    let actions = w302_actions(&mut lsp, &uri, source);
    assert_fix_applies(
        &actions,
        source,
        "Add catch result variable(s)",
        "catch {error oops} result ;# best effort\n",
    );
}

#[test]
fn test_w302_result_capture_action_does_not_overshoot_an_empty_body() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "catch {}\n";
    let actions = w302_actions(&mut lsp, &uri, source);
    assert_fix_applies(
        &actions,
        source,
        "Add catch result variable(s)",
        "catch {} result\n",
    );
}

#[test]
fn test_w302_no_fix_when_result_present() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "catch {error oops} result\n");
    // Fabricate the W302 range an editor would send; the server must still
    // decline because the source already captures a result variable.
    let d = json!({
        "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 4 } },
        "code": "W302",
        "message": "catch without a result variable silently swallows errors.",
        "source": "tcl-lsp",
    });
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((0, 0), (0, 4)),
        json!([d]),
        &["quickfix"],
    );
    assert!(new_texts(&actions).is_empty());
}

#[test]
fn test_e004_extra_words_offers_merge_into_body_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if {1} {a} {b} {c}\n");
    let e004 = with_code(&diags, "E004");
    assert!(!e004.is_empty(), "expected an E004 diagnostic");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((0, 15), (0, 18)),
        json!(e004),
        &["quickfix"],
    );
    assert!(
        titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("merge"))
    );
    assert!(new_texts(&actions).iter().any(|nt| nt == "{{b} {c}}"));
}

#[test]
fn test_e004_dangling_elseif_offers_remove_clause_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if {1} {a} elseif\n");
    let e004 = with_code(&diags, "E004");
    assert!(!e004.is_empty(), "expected an E004 diagnostic");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((0, 12), (0, 18)),
        json!(e004),
        &["quickfix"],
    );
    assert!(
        titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("remove"))
    );
    assert!(new_texts(&actions).iter().any(String::is_empty));
}

#[test]
fn test_e004_missing_first_clause_offers_no_fix() {
    // `if {1}` has no well-formed prefix to fall back to — no fix.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if {1}\n");
    let e004 = with_code(&diags, "E004");
    assert!(!e004.is_empty(), "expected an E004 diagnostic");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((0, 3), (0, 6)),
        json!(e004),
        &["quickfix"],
    );
    assert!(new_texts(&actions).is_empty(), "got {actions:?}");
}

#[test]
fn test_w004_offers_remove_option_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "# tcl-dialect: tcl8.6\nlsearch -stride 2 {a b c d} b\n";
    let diags = lsp.open_ready(&uri, src);
    let w004 = with_code(&diags, "W004");
    assert!(!w004.is_empty(), "expected a W004 diagnostic: {diags:?}");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 0), (1, 30)),
        json!(w004),
        &["quickfix"],
    );
    assert!(
        titles(&actions).iter().any(|t| t.contains("-stride")),
        "expected a 'Remove ...-stride...' quick fix: {:?}",
        titles(&actions)
    );
    assert!(
        new_texts(&actions).iter().any(String::is_empty),
        "the remove-option fix deletes text (empty newText): {:?}",
        new_texts(&actions)
    );
}

/// T102 (option injection) is dialect-general, not iRules-specific, so its
/// `--`-insertion fix must reach the code-action response for a plain `tcl`
/// document too — not only under `f5-irules` (see `irules::t102_insert_double_dash`).
#[test]
fn test_t102_insert_double_dash_default_dialect() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set pattern [gets stdin]\nregexp $pattern $haystack\n",
    );
    let t102 = with_code(&diags, "T102");
    assert!(
        !t102.is_empty(),
        "expected a T102 diagnostic to drive the quick fix, got {diags:?}"
    );
    let t102_range = t102[0]["range"].clone();
    let actions = code_actions_only(&mut lsp, &uri, t102_range, json!(t102), &["quickfix"]);
    let fixes: Vec<Value> = actions
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter(|a| action_title(a).contains("--"))
        .cloned()
        .collect();
    assert!(
        !fixes.is_empty(),
        "expected at least one '--' quick fix, got {actions:?}"
    );
    assert!(new_texts(&json!(fixes)).iter().any(|s| s == "-- "));
}

/// The `set matched [regexp $pattern $s]` capture idiom must fire T102
/// exactly like the bare `regexp $pattern $s` call it wraps — a false
/// negative in the taint pass's statement-shape handling, not a code-action
/// concern, but only observable end-to-end through published diagnostics.
#[test]
fn test_t102_fires_for_assign_value_wrapped_call() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set pattern [gets stdin]\nset result [regexp $pattern $haystack]\n",
    );
    let t102 = with_code(&diags, "T102");
    assert!(
        !t102.is_empty(),
        "expected T102 for tainted $pattern inside `set result [regexp ...]`, got {diags:?}"
    );
}

#[test]
fn test_extract_proc_available_without_diagnostics() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set value 42\nputs $value\nputs done\n");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 0), (2, 0)),
        json!([]),
        &["refactor.extract"],
    );
    assert!(
        titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("extract"))
    );
}

#[test]
fn test_extract_proc_snippets() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set value 42\nputs $value\nputs done\n");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 0), (2, 0)),
        json!([]),
        &["refactor.extract"],
    );
    let extract = kinds(&actions, "refactor.extract");
    assert!(!extract.is_empty());
    let snippets = new_texts(&json!(extract));
    assert!(
        snippets
            .iter()
            .any(|s| s.contains("proc extracted_proc {value}"))
    );
    assert!(snippets.iter().any(|s| s.contains("extracted_proc $value")));
}

/// Every edit of the one action whose title starts with `prefix`, applied to
/// `source` from the last edit backwards so earlier ranges stay valid.
fn apply_single_action(actions: &Value, source: &str, prefix: &str) -> String {
    let matching: Vec<&Value> = actions
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| action_title(a).starts_with(prefix))
        .collect();
    assert_eq!(matching.len(), 1, "one {prefix:?} action: {actions:?}");
    let mut edits = action_edits(&json!(matching), |_| true);
    let key = |rng: &Value| {
        (
            rng["start"]["line"].as_u64(),
            rng["start"]["character"].as_u64(),
        )
    };
    edits.sort_by_key(|(rng, _)| std::cmp::Reverse(key(rng)));
    edits
        .iter()
        .fold(source.to_owned(), |text, (rng, new_text)| {
            apply_edit(&text, rng, new_text)
        })
}

#[test]
fn test_extract_variable_keeps_an_existing_result_variable_2635() {
    // C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 print `3` then `old`.
    // Assigning the extracted word to the existing `result` prints `3` twice.
    let source = "set result old\nputs [string length abc]\nputs $result\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 5), (1, 24)),
        json!([]),
        &["refactor.extract"],
    );
    assert_eq!(
        apply_single_action(&actions, source, "Extract into variable"),
        "set result old\nset result_2 [string length abc]\nputs $result_2\nputs $result\n",
    );
}

/// The `refactor.extract` actions named "Extract selection into proc" for a
/// selection of `source`, requested through the real server.
fn extract_proc_actions(lsp: &mut Lsp, uri: &str, from: (u32, u32), to: (u32, u32)) -> Vec<Value> {
    let actions = code_actions_only(lsp, uri, range(from, to), json!([]), &["refactor.extract"]);
    kinds(&actions, "refactor.extract")
        .into_iter()
        .filter(|a| action_title(a) == "Extract selection into proc")
        .collect()
}

#[test]
fn test_extract_proc_carries_a_caller_write_through_upvar() {
    // The original prints `1` then `after=1`. Moving the `set x 1` into a
    // proc *local* would leave the caller with its old value, printing
    // `after=0`. The generated proc must take the
    // variable by name and re-bind it with `upvar 1`, so the assignment
    // lands back in the caller's frame.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 0\nset x 1\nputs $x\nputs \"after=$x\"\n");
    let extract = extract_proc_actions(&mut lsp, &uri, (1, 0), (3, 0));
    assert_eq!(extract.len(), 1, "{extract:?}");
    let snippets = new_texts(&json!(extract));
    assert!(
        snippets.iter().any(|s| s.contains("upvar 1 $xName x")),
        "the write must reach the caller's frame: {snippets:?}"
    );
    assert!(
        snippets.iter().any(|s| s.trim_end() == "extracted_proc x"),
        "the call passes the variable's name, not its value: {snippets:?}"
    );
}

#[test]
fn test_extract_proc_refuses_a_selection_containing_return() {
    // `return` acts on the call frame: inside a new proc it would return from
    // that proc rather than from the enclosing one.  Refused with a reason.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc f {} {\n    set x 1\n    return $x\n}\n");
    let extract = extract_proc_actions(&mut lsp, &uri, (2, 0), (3, 0));
    assert_eq!(extract.len(), 1, "{extract:?}");
    let reason = extract[0]
        .get("disabled")
        .and_then(|d| d.get("reason"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("expected a refusal reason: {:?}", extract[0]));
    assert!(reason.contains("call frame"), "{reason}");
}

#[test]
fn test_extract_proc_refuses_a_selection_inside_a_namespace_eval() {
    // The extracted proc would be created in a different namespace from the
    // one the moved code ran in.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "namespace eval app {\n    set x 1\n    puts $x\n}\n");
    let extract = extract_proc_actions(&mut lsp, &uri, (2, 0), (3, 0));
    assert_eq!(extract.len(), 1, "{extract:?}");
    let reason = extract[0]
        .get("disabled")
        .and_then(|d| d.get("reason"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("expected a refusal reason: {:?}", extract[0]));
    assert!(reason.contains("namespace"), "{reason}");
}

#[test]
fn test_inline_proc_binds_a_declared_default() {
    // C Tcl 9 prints `hello world`: the omitted argument takes the parameter's
    // declared default.  A textual splice must not emit `puts "hello $name"`,
    // which errors on an unset variable.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "proc greet {{name world}} { puts $name }\ngreet\n";
    lsp.open_ready(&uri, source);
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 1), (1, 1)),
        json!([]),
        &["refactor.inline"],
    );
    let inline = kinds(&actions, "refactor.inline");
    assert_eq!(inline.len(), 1, "{actions:?}");
    assert!(
        new_texts(&json!(inline)).iter().any(|s| s == "puts world"),
        "the default must bind: {inline:?}"
    );
}

#[test]
fn test_inline_proc_refuses_a_braced_argument_with_a_reason() {
    // `greet {a b}` passes the *value* `a b`.  Splicing the written word made
    // the body print the braces, so the transform refuses and explains.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc greet {name} { puts \"hello $name\" }\ngreet {a b}\n",
    );
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 1), (1, 1)),
        json!([]),
        &["refactor.inline"],
    );
    let inline = kinds(&actions, "refactor.inline");
    assert_eq!(inline.len(), 1, "{actions:?}");
    let reason = inline[0]
        .get("disabled")
        .and_then(|d| d.get("reason"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("expected a refusal reason: {:?}", inline[0]));
    assert!(reason.contains("plain word"), "{reason}");
}

#[test]
fn test_extract_proc_attaches_rename_command() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set value 42\nputs $value\nputs done\n");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 0), (2, 0)),
        json!([]),
        &["refactor.extract"],
    );
    // The extract-*proc* action carries the rename; extract-variable shares
    // the `refactor.extract` kind, so select by title rather than by index.
    let extract: Vec<Value> = kinds(&actions, "refactor.extract")
        .into_iter()
        .filter(|a| action_title(a) == "Extract selection into proc")
        .collect();
    assert_eq!(extract.len(), 1, "{actions:?}");
    let cmd = extract[0].get("command").cloned().unwrap_or(Value::Null);
    assert!(!cmd.is_null());
    assert_eq!(
        cmd.get("command").and_then(Value::as_str),
        Some("tclLsp.renameSymbolAtPosition")
    );
    let args = cmd
        .get("arguments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let line = args[0].as_i64().unwrap();
    let start = args[1].as_i64().unwrap();
    let end = args[2].as_i64().unwrap();
    // The definition is inserted above the selection (line 1), not at line 0:
    // placing it at the top of the file would put it before any `package
    // require` / `namespace` prologue.
    assert_eq!(line, 1);
    assert_eq!(start, i64::try_from("proc ".len()).unwrap());
    assert_eq!(end, start + i64::try_from("extracted_proc".len()).unwrap());
}

#[test]
fn test_inline_proc_available() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc greet {name} { puts $name }\ngreet Bob\n");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 1), (1, 1)),
        json!([]),
        &["refactor.inline"],
    );
    let inline = kinds(&actions, "refactor.inline");
    assert!(!inline.is_empty());
    assert!(
        new_texts(&json!(inline))
            .iter()
            .any(|s| s.contains("puts Bob"))
    );
}

#[test]
fn test_inline_proc_refuses_a_returning_proc_with_a_reason() {
    // `return` acts on the call frame: inlined into the caller it would
    // return from the *caller*, not from the proc.  The action is surfaced
    // greyed out with LSP's `disabled.reason` rather than silently omitted,
    // so the user can tell "cannot be done here" from "is broken".
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc wrap {x} { return $x }\nwrap value\n");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 1), (1, 1)),
        json!([]),
        &["refactor.inline"],
    );
    let inline = kinds(&actions, "refactor.inline");
    assert_eq!(inline.len(), 1, "{actions:?}");
    let reason = inline[0]
        .get("disabled")
        .and_then(|d| d.get("reason"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("expected a refusal reason: {:?}", inline[0]));
    assert!(reason.contains("call frame"), "{reason}");
    assert!(
        new_texts(&json!(inline)).is_empty(),
        "a refused action carries no edits: {inline:?}"
    );
}

/// The `_rewrite` helper: request `refactor.rewrite`-only actions.
fn rewrite(lsp: &mut Lsp, uri: &str, start: (u32, u32), end: (u32, u32)) -> Vec<Value> {
    let actions = code_actions_only(
        lsp,
        uri,
        range(start, end),
        json!([]),
        &["refactor.rewrite"],
    );
    kinds(&actions, "refactor.rewrite")
}

#[test]
fn test_demorgan_forward() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "if {!($a && $b)} { puts yes }\n");
    let dm: Vec<Value> = rewrite(&mut lsp, &uri, (0, 4), (0, 15))
        .into_iter()
        .filter(|a| action_title(a).contains("De Morgan"))
        .collect();
    assert_eq!(dm.len(), 1);
    assert!(
        new_texts(&json!(dm))
            .iter()
            .any(|s| s.contains("!$a || !$b"))
    );
}

#[test]
fn test_demorgan_reverse() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "if {!$a || !$b} { puts yes }\n");
    let dm: Vec<Value> = rewrite(&mut lsp, &uri, (0, 4), (0, 14))
        .into_iter()
        .filter(|a| action_title(a).contains("De Morgan"))
        .collect();
    assert_eq!(dm.len(), 1);
    assert!(
        new_texts(&json!(dm))
            .iter()
            .any(|s| s.contains("!($a && $b)"))
    );
}

#[test]
fn test_invert_expression() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "if {$a == $b} { puts yes }\n");
    let inv: Vec<Value> = rewrite(&mut lsp, &uri, (0, 4), (0, 12))
        .into_iter()
        .filter(|a| action_title(a).contains("Invert"))
        .collect();
    assert_eq!(inv.len(), 1);
    assert!(
        new_texts(&json!(inv))
            .iter()
            .any(|s| s.contains("$a != $b"))
    );
}

#[test]
fn test_no_actions_for_non_expression_selection() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "puts hello\n");
    let acts = rewrite(&mut lsp, &uri, (0, 0), (0, 4));
    assert!(
        !acts
            .iter()
            .any(|a| action_title(a).contains("De Morgan") || action_title(a).contains("Invert"))
    );
}

#[test]
fn test_no_actions_for_empty_selection() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "if {$a == $b} { puts yes }\n");
    let acts = rewrite(&mut lsp, &uri, (0, 5), (0, 5));
    assert!(
        !acts
            .iter()
            .any(|a| action_title(a).contains("De Morgan") || action_title(a).contains("Invert"))
    );
}

#[test]
fn test_invert_subexpression_in_compound() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "if {$a == $b && $c < $d} { puts yes }\n");
    let inv: Vec<Value> = rewrite(&mut lsp, &uri, (0, 16), (0, 23))
        .into_iter()
        .filter(|a| action_title(a).contains("Invert"))
        .collect();
    assert_eq!(inv.len(), 1);
}

#[test]
fn test_simple_continuation_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "# hello \\\nworld");
    let d = diag("W115", "Backslash-newline in comment", (0, 0), (1, 4));
    let actions = lsp.code_actions(&uri, range((0, 0), (1, 4)), json!([d]));
    let fixes: Vec<Value> = actions
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter(|a| action_title(a).contains("per-line"))
        .cloned()
        .collect();
    assert_eq!(fixes.len(), 1);
    let snippet = &new_texts(&json!(fixes))[0];
    assert!(snippet.contains("# hello"));
    assert!(snippet.contains("# world"));
    assert!(!snippet.contains('\\'));
}

#[test]
fn no_conversion_for_a_disabled_w115() {
    // The lightbulb offers the conversion only for a *shown* W115 —
    // a layer that turns the code off silences the action too, even though
    // the comment shape below is still detectable.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.apply_configuration_settle(
        json!({ "diagnostics": { "W115": false } }),
        &uri,
        |config| {
            config["disabled_diagnostics"]
                .as_array()
                .is_some_and(|codes| codes.iter().any(|code| code == "W115"))
        },
    );
    lsp.open_ready(&uri, "# trailing \\\nset x 1\n");
    let actions = lsp.code_actions(&uri, range((0, 0), (0, 0)), json!([]));
    assert!(
        titles(&actions).iter().all(|t| !t.contains("per-line")),
        "{actions:?}"
    );
}

#[test]
fn test_chained_continuation_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "# line1 \\\nline2 \\\nline3");
    let d = diag("W115", "Backslash-newline in comment", (0, 0), (2, 4));
    let actions = lsp.code_actions(&uri, range((0, 0), (2, 4)), json!([d]));
    let fixes: Vec<Value> = actions
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter(|a| action_title(a).contains("per-line"))
        .cloned()
        .collect();
    assert_eq!(fixes.len(), 1);
    let snippet = &new_texts(&json!(fixes))[0];
    assert!(snippet.contains("# line1"));
    assert!(snippet.contains("# line2"));
    assert!(snippet.contains("# line3"));
}

#[test]
fn test_already_commented_continuation_not_doubled() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "# line1 \\\n# line2");
    let d = diag("W115", "Backslash-newline in comment", (0, 0), (1, 6));
    let actions = lsp.code_actions(&uri, range((0, 0), (1, 6)), json!([d]));
    let fixes: Vec<Value> = actions
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter(|a| action_title(a).contains("per-line"))
        .cloned()
        .collect();
    let texts = new_texts(&json!(fixes));
    let lines: Vec<&str> = texts[0].split('\n').collect();
    assert_eq!(lines[0], "# line1");
    assert_eq!(lines[1], "# line2");
}

#[test]
fn test_ipv4_offers_ipv6_mapped() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set addr 10.0.0.1\n");
    let actions = lsp.code_actions(&uri, range((0, 10), (0, 10)), json!([]));
    assert!(titles(&actions).iter().any(|t| t.contains("IPv6-mapped")));
    assert!(new_texts(&actions).iter().any(|s| s.contains("::ffff:")));
}

#[test]
fn test_ipv6_mapped_offers_ipv4() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set addr ::ffff:192.168.1.1\n");
    let actions = lsp.code_actions(&uri, range((0, 12), (0, 12)), json!([]));
    assert!(titles(&actions).iter().any(|t| t.contains("IPv4")));
    assert!(
        new_texts(&actions)
            .iter()
            .any(|s| s.contains("192.168.1.1"))
    );
}

#[test]
fn test_non_mapped_ipv6_no_ipv4_action() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set addr ::1\n");
    let actions = lsp.code_actions(&uri, range((0, 10), (0, 10)), json!([]));
    assert!(
        !titles(&json!(kinds(&actions, "refactor")))
            .iter()
            .any(|t| t.contains("IPv4"))
    );
}

#[test]
fn test_ipv4_with_prefix_preserves_suffix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set net 10.0.0.0/8\n");
    let actions = lsp.code_actions(&uri, range((0, 10), (0, 10)), json!([]));
    assert!(
        new_texts(&json!(kinds(&actions, "refactor")))
            .iter()
            .any(|s| s.contains("/8"))
    );
}

#[test]
fn test_non_ip_word_no_action() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set name hello\n");
    let actions = lsp.code_actions(&uri, range((0, 10), (0, 10)), json!([]));
    assert!(kinds(&actions, "refactor").is_empty());
}

#[test]
fn test_cursor_past_end_of_line_does_not_crash() {
    // The request must succeed (no server-side IndexError); an empty result
    // comes back as JSON null over the wire rather than [].
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 1\n");
    let result = lsp.code_actions(&uri, range((0, 999), (0, 999)), json!([]));
    assert!(result.is_null() || result.is_array());
}

#[test]
fn test_cursor_on_empty_line_does_not_crash() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 1\n\nset y 2\n");
    let result = lsp.code_actions(&uri, range((1, 0), (1, 0)), json!([]));
    assert!(result.is_null() || result.is_array());
}

#[test]
fn test_cursor_past_last_line_does_not_crash() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 1\n");
    let result = lsp.code_actions(&uri, range((99, 0), (99, 0)), json!([]));
    assert!(result.is_null() || result.is_array());
}

//
// The generate-docstring source action is gated by the resolved
// `tclLsp.formatting.docstringStyle` setting. Its documented
// default is `"none"` — "do not generate or reformat docstrings" — which
// `Lsp::tcl()` reproduces (it sends no `formatting` section at all, so the
// server falls back to that default). Tests that exercise the *generation*
// mechanics therefore opt into `"preceding"` explicitly via
// `Lsp::with_config`; `test_none_is_the_default_and_offers_no_action` pins
// the gate itself.

#[test]
fn test_none_is_the_default_and_offers_no_action() {
    // TN-shape: with no `docstringStyle` configured (`Lsp::tcl()`'s
    // baseline), the resolved setting is `none` and the source action is
    // not offered at all, even for an undocumented proc.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc greet {name} { puts $name }\n");
    let actions = lsp.code_actions(&uri, range((0, 0), (0, 0)), json!([]));
    let sa = kinds(&actions, "source");
    assert!(
        sa.iter()
            .all(|a| !action_title(a).to_lowercase().contains("docstring")),
        "docstringStyle defaults to none; no generate action expected, got {sa:?}",
    );
}

#[test]
fn test_offered_for_undocumented_proc() {
    let mut lsp = Lsp::with_config(json!({ "formatting": { "docstringStyle": "preceding" } }));
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc greet {name} { puts $name }\n");
    let actions = lsp.code_actions(&uri, range((0, 0), (0, 0)), json!([]));
    let sa = kinds(&actions, "source");
    let doc: Vec<Value> = sa
        .into_iter()
        .filter(|a| action_title(a).to_lowercase().contains("docstring"))
        .collect();
    assert_eq!(doc.len(), 1);
    assert!(action_title(&doc[0]).contains("'greet'"));
    // Preceding placement: the edit lands on the declaration line itself.
    let range = first_edit_range(&doc[0]);
    assert_eq!(range["start"]["line"], 0);
    assert_eq!(range["start"]["character"], 0);
}

#[test]
fn test_not_offered_for_documented_proc() {
    let mut lsp = Lsp::with_config(json!({ "formatting": { "docstringStyle": "preceding" } }));
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "# Already documented\nproc greet {name} { puts $name }\n",
    );
    let actions = lsp.code_actions(&uri, range((1, 0), (1, 0)), json!([]));
    let sa = kinds(&actions, "source");
    assert!(
        sa.iter()
            .all(|a| !action_title(a).to_lowercase().contains("docstring"))
    );
}

#[test]
fn test_generated_edit_contains_param_tags() {
    let mut lsp = Lsp::with_config(json!({ "formatting": { "docstringStyle": "preceding" } }));
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc add {a b} { expr {$a + $b} }\n");
    let actions = lsp.code_actions(&uri, range((0, 0), (0, 0)), json!([]));
    let doc: Vec<Value> = kinds(&actions, "source")
        .into_iter()
        .filter(|a| action_title(a).to_lowercase().contains("docstring"))
        .collect();
    let snippets = new_texts(&json!(doc));
    assert!(snippets.iter().any(|s| s.contains("@param a")));
    assert!(snippets.iter().any(|s| s.contains("@param b")));
}

#[test]
fn test_body_style_inserts_inside_the_proc_not_on_the_decl_line() {
    // TP-shape: `docstringStyle: "body"` moves the insertion point off the
    // declaration line and into the body, matching the resolved config
    // rather than always using `Preceding`.
    let mut lsp = Lsp::with_config(json!({ "formatting": { "docstringStyle": "body" } }));
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc greet {name} {\n    puts $name\n}\n");
    let actions = lsp.code_actions(&uri, range((0, 0), (0, 0)), json!([]));
    let doc: Vec<Value> = kinds(&actions, "source")
        .into_iter()
        .filter(|a| action_title(a).to_lowercase().contains("docstring"))
        .collect();
    assert_eq!(doc.len(), 1);
    let edit_range = first_edit_range(&doc[0]);
    assert_eq!(edit_range["start"]["line"], 0);
    assert!(
        edit_range["start"]["character"].as_u64().unwrap() > 0,
        "body placement must not sit at column 0 of the decl line: {edit_range:?}",
    );
}

#[test]
fn test_eval_string_to_list_action() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "eval \"process $x\"\n");
    let w101 = with_code(&diags, "W101");
    assert!(!w101.is_empty());
    let actions = lsp.code_actions(&uri, range((0, 0), (0, 17)), json!(w101));
    assert!(
        new_texts(&actions)
            .iter()
            .any(|s| s.contains("[list process $x]"))
    );
}

#[test]
fn test_no_profiles_action_for_tcl_dialect() {
    // On the plain-Tcl server, a proc never gets an F5 "# Profiles:" header
    // action.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc hello {} { puts hi }\n");
    let actions = lsp.code_actions(&uri, range((0, 0), (0, 0)), json!([]));
    let sa = kinds(&actions, "source");
    assert!(sa.iter().all(|a| !action_title(a).contains("Profiles")));
}

#[test]
fn test_e100_offers_insert_bracket_before_known_command() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x string length]\n");
    let e100 = with_code(&diags, "E100");
    assert!(!e100.is_empty(), "expected an E100 diagnostic");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((0, 0), (0, 20)),
        json!(e100),
        &["quickfix"],
    );
    assert!(
        titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("insert") && t.contains('[')),
        "{:?}",
        titles(&actions)
    );
    assert!(new_texts(&actions).iter().any(|s| s == "["));
}

#[test]
fn test_e100_offers_insert_bracket_before_user_proc() {
    // The bracket-insertion heuristic must recognise a call to an
    // already-declared user proc, not just a registry builtin.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc myHelper {a b} {return $a}\nset y myHelper arg1 arg2]\n";
    let diags = lsp.open_ready(&uri, src);
    let e100 = with_code(&diags, "E100");
    assert!(!e100.is_empty(), "expected an E100 diagnostic");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 0), (1, 26)),
        json!(e100),
        &["quickfix"],
    );
    assert!(new_texts(&actions).iter().any(|s| s == "["));
}

#[test]
fn test_e100_no_fix_offered_without_known_command_or_overflow() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "blah]\n");
    let e100 = with_code(&diags, "E100");
    assert!(!e100.is_empty(), "expected an E100 diagnostic");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((0, 0), (0, 5)),
        json!(e100),
        &["quickfix"],
    );
    // No recognisable command / arity overflow, so the E100-specific
    // bracket-insertion fix must not be offered (other, unrelated
    // quickfixes for the range — e.g. a W123 "did you mean" suggestion
    // on the unresolved `blah` command — may still appear).
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("insert") && t.contains('[')),
        "{:?}",
        titles(&actions)
    );
}

#[test]
fn test_e102_offers_remove_extra_brace_for_isolated_line() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x 1\n}\n");
    let e102 = with_code(&diags, "E102");
    assert!(!e102.is_empty(), "expected an E102 diagnostic");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 0), (1, 1)),
        json!(e102),
        &["quickfix"],
    );
    assert!(
        titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("remove")),
        "{:?}",
        titles(&actions)
    );
    assert!(new_texts(&actions).iter().any(String::is_empty));
}

#[test]
fn test_e102_no_fix_offered_for_embedded_brace() {
    // `foo}bar` is flagged but not auto-fixed — deleting one character
    // out of a bareword isn't a safe guess the way an isolated stray-brace
    // line is.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "foo}bar\n");
    let e102 = with_code(&diags, "E102");
    assert!(!e102.is_empty(), "expected an E102 diagnostic");
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((0, 0), (0, 7)),
        json!(e102),
        &["quickfix"],
    );
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("remove") && t.contains('}')),
        "{:?}",
        titles(&actions)
    );
}

#[test]
fn test_s100_offers_noqa_suppress_action() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x hello\nincr x\n");
    let s100 = with_code(&diags, "S100");
    assert!(!s100.is_empty(), "expected an S100 to drive the quick fix");
    let actions = lsp.code_actions(&uri, range((1, 0), (1, 6)), json!(s100));
    assert!(
        titles(&actions)
            .iter()
            .any(|t| t == "Suppress S100 with a noqa comment"),
        "expected an S100 noqa-suppress action, got {actions:?}"
    );
    assert!(new_texts(&actions).iter().any(|s| s == "# noqa: S100\n"));
}

/// (Regression guard) `eq` against a numeric literal never offers a
/// numeric-comparison rewrite, even when both operands are provably
/// numeric — `eq`/`ne`/`lt`/`le`/`gt`/`ge` compare the operands' *string*
/// representations, never their numeric value (`"10" lt "2"` is true,
/// `10 < 2` is false), so no such rewrite is ever semantics-preserving. The
/// S100 diagnostic still fires, and the generic noqa suppress is still
/// offered — only the (unsound) mechanical rewrite is withheld.
#[test]
fn test_s100_eq_numeric_offers_no_numeric_comparison_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x 42\nset z [expr {$x eq 42}]\n");
    let s100 = with_code(&diags, "S100");
    assert!(!s100.is_empty(), "expected an S100 to drive the quick fix");
    let actions = lsp.code_actions(&uri, range((1, 0), (1, 25)), json!(s100));
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t.contains("numeric comparison")),
        "must never offer a semantics-changing numeric rewrite, got {actions:?}"
    );
    assert!(
        titles(&actions)
            .iter()
            .any(|t| t == "Suppress S100 with a noqa comment"),
        "expected the noqa suppress action to still be offered, got {actions:?}"
    );
}

// Analyser-carried quick fixes, end-to-end: each case drives the published
// diagnostic back into `codeAction` (exactly what an editor does) and pins
// the fix by title plus the *applied* edit — never the diagnostic message,
// which is free to be reworded. Covers W120 / W123 / W001 / W213 / W216 /
// W217, plus the style rewrites W104 / W114 / W201 (the last lifted from
// the compiler-checks stream rather than the analyser); the iRules-only
// analyser fixes (IRULE2001/5005/6001) run against the dedicated iRules
// server in `irules.rs`.

/// The quickfix-only actions for `code`, requested over the first such
/// diagnostic's own range with the published diagnostics as context —
/// panics (with the full diagnostic set) when the diagnostic is absent.
fn quickfixes_for_code(lsp: &mut Lsp, uri: &str, diags: &[Value], code: &str) -> Value {
    let matching = with_code(diags, code);
    assert!(
        !matching.is_empty(),
        "expected a {code} diagnostic to drive the quick fix, got {diags:?}"
    );
    let rng = matching[0]["range"].clone();
    code_actions_only(lsp, uri, rng, json!(matching), &["quickfix"])
}

/// E006: an overlong grouped formal is the one malformed parameter shape
/// whose structural repair is unambiguous.  The analyser carries a
/// review-required edit which the LSP publishes as an ordinary quick fix.
#[test]
fn test_e006_offers_split_grouped_formals_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc invalid {{a b c}} {}\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "E006");
    assert_fix_applies(
        &actions,
        src,
        "Split the grouped fields into separate parameters",
        "proc invalid {a b c} {}\n",
    );
}

/// E006: qualified and array-element names have several plausible intended
/// spellings, so the LSP must not manufacture a rewrite for either form.
#[test]
fn test_e006_abstains_from_ambiguous_name_repairs() {
    for (suffix, src) in [
        ("qualified", "proc invalid {a::b} {}\n"),
        ("array", "proc invalid {a(x)} {}\n"),
    ] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri(suffix);
        let diags = lsp.open_ready(&uri, src);
        let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "E006");
        assert!(
            !titles(&actions)
                .iter()
                .any(|title| title == "Split the grouped fields into separate parameters"),
            "ambiguous name repair must be withheld: {actions:?}"
        );
    }
}

/// W146: a complete literal trace operation list keeps every valid member and
/// removes only the member the selected trace type rejects. The analyser marks
/// this action `RequiresReview`, so it is offered individually and never through
/// Fix All Safe Issues.
#[test]
fn test_w146_removes_only_invalid_trace_operation_members() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "trace add variable item {read rename write} callback\n";
    let diagnostics = lsp.open_ready(&uri, source);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diagnostics, "W146");
    assert_fix_applies(
        &actions,
        source,
        "Remove invalid member(s) 'rename'",
        "trace add variable item {read write} callback\n",
    );
    let fixed = lsp.execute_command("tcl-lsp.fixAllSafeIssues", serde_json::json!([uri]));
    assert_eq!(
        fixed.get("source").and_then(Value::as_str),
        Some(source),
        "the RequiresReview W146 action must not enter Fix All Safe Issues"
    );
}

/// Removing every member would leave Tcl's invalid empty operation list, so
/// W146 diagnoses the all-invalid literal but offers no rewrite.
#[test]
fn test_w146_all_invalid_trace_operations_offer_no_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "trace add command worker {read write} callback\n";
    let diagnostics = lsp.open_ready(&uri, source);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diagnostics, "W146");
    assert!(
        new_texts(&actions).is_empty(),
        "unexpected W146 fix: {actions:?}"
    );
}

/// W120: the missing-`package require` diagnostic carries an insertion fix
/// that adds the require line at the top of the file (no requires exist yet).
#[test]
fn test_w120_offers_insert_package_require_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "canvas .c -width 10\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W120");
    assert_fix_applies(
        &actions,
        src,
        "Add 'package require Tk'",
        "package require Tk\ncanvas .c -width 10\n",
    );
}

/// W144 lifecycle replacements are registry hooks, so the LSP receives the
/// analyser edit without knowing which deprecated command/subcommand emitted
/// it. `interp slaves` remains executable in Tcl 9, but `children` is the
/// documented, semantics-equivalent spelling.
#[test]
fn test_w144_offers_registry_lifecycle_subcommand_fix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "# tcl-dialect: tcl9.0\ninterp slaves\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W144");
    assert_fix_applies(
        &actions,
        src,
        "Replace deprecated 'slaves' with 'children'",
        "# tcl-dialect: tcl9.0\ninterp children\n",
    );
}

/// W120 FP guard: with the require already present the diagnostic is silent
/// and no insert fix is offered.
#[test]
fn test_w120_no_insert_fix_when_require_present() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "package require Tk\ncanvas .c -width 10\n");
    assert!(
        with_code(&diags, "W120").is_empty(),
        "no W120 with the require present: {diags:?}"
    );
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 0), (1, 19)),
        json!([]),
        &["quickfix"],
    );
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t == "Add 'package require Tk'"),
        "{actions:?}"
    );
}

// The evidence-gated fuzzy package suggestion.
//
// This action changes what the interpreter loads and runs the package's
// initialisation code, so the server must offer it only over a *command
// head* that resolution could not satisfy — never merely any
// identifier-shaped word under the cursor, including one inside a comment or
// a string.

/// The quickfix titles the server offers at `position` in `source`, with the
/// published diagnostics fed back as context — the exact flow an editor's
/// lightbulb drives.
fn quickfix_titles_at(source: &str, position: (u32, u32)) -> Vec<String> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, source);
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range(position, position),
        json!(diags),
        &["quickfix"],
    );
    titles(&actions)
}

#[test]
fn test_package_suggestion_offered_on_an_unresolved_command_head() {
    // `http` names a registered package and `http::fetchall` resolves to
    // nothing, so the suggestion is evidence-backed.
    let offered = quickfix_titles_at("http::fetchall $url\n", (0, 3));
    assert!(
        offered.iter().any(|t| t == "Add 'package require http'"),
        "{offered:?}"
    );
}

#[test]
fn test_package_suggestion_not_offered_inside_a_comment() {
    let offered = quickfix_titles_at("# see http::fetchall for details\n", (0, 10));
    assert!(
        !offered
            .iter()
            .any(|t| t.starts_with("Add 'package require")),
        "a comment is not a call site: {offered:?}"
    );
}

#[test]
fn test_package_suggestion_not_offered_inside_a_string() {
    let offered = quickfix_titles_at("set example \"http::fetchall\"\n", (0, 16));
    assert!(
        !offered
            .iter()
            .any(|t| t.starts_with("Add 'package require")),
        "quoted data is not a call site: {offered:?}"
    );
}

#[test]
fn test_package_suggestion_not_offered_on_an_argument_word() {
    let offered = quickfix_titles_at("dict set docs command http::fetchall\n", (0, 25));
    assert!(
        !offered
            .iter()
            .any(|t| t.starts_with("Add 'package require")),
        "an argument word is not a call site: {offered:?}"
    );
}

#[test]
fn test_package_suggestion_not_offered_on_a_local_definition() {
    // The file defines the very command a package would provide, both at the
    // `proc` name word and at the later call.
    let source = "proc http::fetchall {url} {}\nhttp::fetchall http://x\n";
    for position in [(0u32, 8u32), (1, 3)] {
        let offered = quickfix_titles_at(source, position);
        assert!(
            !offered
                .iter()
                .any(|t| t.starts_with("Add 'package require")),
            "locally defined at {position:?}: {offered:?}"
        );
    }
}

/// W123: the unknown-command did-you-mean suggestion carries a replacement
/// fix covering exactly the misspelt head.
#[test]
fn test_w123_offers_did_you_mean_replacement() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "putss hello\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W123");
    assert_fix_applies(&actions, src, "Replace with 'puts'", "puts hello\n");
}

/// W123 guard: when no candidate is within the edit-distance budget the
/// diagnostic still fires but carries no replacement action.
#[test]
fn test_w123_no_replacement_without_near_candidate() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "zq9 1 2\n");
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W123");
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t.starts_with("Replace with")),
        "no candidate is within one edit of 'zq9': {actions:?}"
    );
}

/// W001: the unknown-subcommand did-you-mean suggestion carries a
/// replacement fix covering exactly the misspelt subcommand word.
#[test]
fn test_w001_offers_subcommand_did_you_mean_replacement() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "string lenght abc\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W001");
    assert_fix_applies(
        &actions,
        src,
        "Replace with 'length'",
        "string length abc\n",
    );
}

/// W123 FP guard: `exists`/`get` called bare from inside
/// a proc lexically defined under `::tcl::dict` are the real, separately
/// -callable `::tcl::dict::exists` / `::tcl::dict::get` builtins, not unknown
/// commands — no diagnostic, and critically no "Replace with 'exit'"
/// quickfix either. Offering that quickfix here would, if applied,
/// silently turn `if {[exists $d $k]} {...}` into
/// `if {[exit $d $k]} {...}` — terminating the process instead of testing
/// dict membership.
#[test]
fn test_w123_no_harmful_exit_replacement_for_dict_ensemble_bare_exists() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc ::tcl::dict::myhelper {d k} {\n    if {[exists $d $k]} { return [get $d $k] }\n    return MISSING\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        with_code(&diags, "W123").is_empty(),
        "bare exists/get inside ::tcl::dict must not fire W123: {diags:?}"
    );
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 9), (1, 15)),
        json!([]),
        &["quickfix"],
    );
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t.starts_with("Replace with")),
        "must never offer to replace 'exists' with 'exit': {actions:?}"
    );
}

/// W001 FP guard: a unique-prefix abbreviation is valid ensemble dispatch —
/// no diagnostic, and no replacement action either.
#[test]
fn test_w001_no_action_for_unique_prefix_abbreviation() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "string le abc\n");
    assert!(
        with_code(&diags, "W001").is_empty(),
        "`string le` abbreviates `length`; must not fire W001: {diags:?}"
    );
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((0, 7), (0, 9)),
        json!([]),
        &["quickfix"],
    );
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t.starts_with("Replace with")),
        "{actions:?}"
    );
}

/// W213: `unset` of a possibly-undefined variable carries a fix that splices
/// ` -nocomplain` in right after the `unset` word.
#[test]
fn test_w213_offers_nocomplain_insertion() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc foo {} { unset xs }\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W213");
    assert_fix_applies(
        &actions,
        src,
        "Add '-nocomplain' to unset",
        "proc foo {} { unset -nocomplain xs }\n",
    );
}

/// W213 FP guard: `-nocomplain` already present — no diagnostic and no
/// insertion action.
#[test]
fn test_w213_no_action_when_nocomplain_present() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc foo {} { unset -nocomplain xs }\n");
    assert!(
        with_code(&diags, "W213").is_empty(),
        "-nocomplain suppresses W213: {diags:?}"
    );
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((0, 14), (0, 34)),
        json!([]),
        &["quickfix"],
    );
    assert!(
        !titles(&actions).iter().any(|t| t.contains("-nocomplain")),
        "{actions:?}"
    );
}

/// W216 pattern 1: value-position `${arr}(x)` parses as scalar `${arr}` plus
/// literal `(x)`; the fix rewrites the whole word to `$arr(x)`.
#[test]
fn test_w216_offers_brace_form_array_replacement() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set arr(x) 1\nputs ${arr}(x)\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W216");
    assert_fix_applies(
        &actions,
        src,
        "Replace with `$arr(x)`",
        "set arr(x) 1\nputs $arr(x)\n",
    );
}

/// W216 pattern 2: `${arr($i)}` applies no substitution to `$i` (the brace
/// form is literal); the fix rewrites to `$arr($i)` so the index substitutes.
#[test]
fn test_w216_offers_fix_for_brace_wrapped_index_substitution() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set arr(k) 1\nset i k\nputs ${arr($i)}\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W216");
    assert_fix_applies(
        &actions,
        src,
        "Replace with `$arr($i)`",
        "set arr(k) 1\nset i k\nputs $arr($i)\n",
    );
}

/// W216 FP guard: in a variable-name position `${name}(idx)` is the
/// legitimate indirect-array idiom — no diagnostic and no replacement.
#[test]
fn test_w216_no_action_for_indirect_array_name_position() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set token ::http::1\nset ${token}(status) eof\n");
    assert!(
        with_code(&diags, "W216").is_empty(),
        "name-position use is the indirect-array idiom: {diags:?}"
    );
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 0), (1, 24)),
        json!([]),
        &["quickfix"],
    );
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t.starts_with("Replace with `$token")),
        "{actions:?}"
    );
}

/// W217: an `unset` whose options consume every argument unsets nothing; the
/// fix prepends `--` so the following words become variable names.
#[test]
fn test_w217_offers_terminator_insertion() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "unset -nocomplain\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W217");
    assert_fix_applies(
        &actions,
        src,
        "Insert '--' so the following words are variable names",
        "unset -- -nocomplain\n",
    );
}

/// W217 FP guard: a real variable name follows the option — the call unsets
/// something, so no diagnostic and no terminator action.
#[test]
fn test_w217_no_action_when_a_variable_follows() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x 1\nunset -nocomplain x\n");
    assert!(
        with_code(&diags, "W217").is_empty(),
        "a real variable name is unset: {diags:?}"
    );
    let actions = code_actions_only(
        &mut lsp,
        &uri,
        range((1, 0), (1, 19)),
        json!([]),
        &["quickfix"],
    );
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t.starts_with("Insert '--'")),
        "{actions:?}"
    );
}

/// W104: the two-word leading-space `append` carries a whole-command
/// `lappend` rewrite.
#[test]
fn test_w104_offers_lappend_rewrite() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set item x\nset items {}\nappend items \" $item\"\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W104");
    assert_fix_applies(
        &actions,
        src,
        "Rewrite with `lappend`",
        "set item x\nset items {}\nlappend items $item\n",
    );
}

/// W104 guard: the trailing-space shape still fires the hint but offers no
/// rewrite — `lappend` would move the separator to the other side.
#[test]
fn test_w104_no_rewrite_for_trailing_space() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "append msg \"item \"\n");
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W104");
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t == "Rewrite with `lappend`"),
        "trailing-space append is not a mechanical lappend: {actions:?}"
    );
}

/// W114: the redundant nested `[expr {…}]` inside a braced outer expression
/// carries an unwrap fix, parenthesised for a compound inner body.
#[test]
fn test_w114_offers_parenthesised_unwrap() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set a 1\nset b 3\nif {$a && [expr {$b + 1}]} { puts hi }\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W114");
    assert_fix_applies(
        &actions,
        src,
        "Unwrap the nested `expr`",
        "set a 1\nset b 3\nif {$a && ($b + 1)} { puts hi }\n",
    );
}

/// W114: a lone-`$var` inner body inlines bare — the parentheses would be
/// noise around a single atom.
#[test]
fn test_w114_atom_unwrap_drops_parentheses() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set x 2\nset y [expr {[expr {$x}] + 1}]\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W114");
    assert_fix_applies(
        &actions,
        src,
        "Unwrap the nested `expr`",
        "set x 2\nset y [expr {$x + 1}]\n",
    );
}

/// W114 guard: an unbraced inner body still fires the warning but offers no
/// unwrap — inlining it would re-expose the text to substitution.
#[test]
fn test_w114_no_unwrap_for_unbraced_inner_body() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x 1\nif {[expr $x + 1] > 0} {}\n");
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W114");
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t == "Unwrap the nested `expr`"),
        "unbraced inner body must stay message-only: {actions:?}"
    );
}

/// W201: the manual path concatenation carries a `[file join …]` rewrite of
/// exactly the value word (the leading `/` stays, keeping the path
/// absolute). The rewrite spells the variable in the lowered `${x}` form.
#[test]
fn test_w201_offers_file_join_rewrite() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set x 42\nset p \"/tmp/$x\"\n";
    let diags = lsp.open_ready(&uri, src);
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W201");
    assert_fix_applies(
        &actions,
        src,
        "Rewrite with `file join`",
        "set x 42\nset p [file join /tmp ${x}]\n",
    );
}

/// W201 guard: a mixed segment (`$n.log` — neither a pure variable nor a
/// pure literal) still fires the hint but offers no rewrite.
#[test]
fn test_w201_no_rewrite_for_mixed_segment() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set n x\nset p \"/var/log/$n.log\"\n");
    let actions = quickfixes_for_code(&mut lsp, &uri, &diags, "W201");
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t == "Rewrite with `file join`"),
        "a mixed segment does not decompose cleanly: {actions:?}"
    );
}

/// Refactor code actions must reach control flow inside an
/// `apply` lambda body.  `apply`'s literal is `ArgRole::LambdaLiteral`, so
/// the refactor descent has to split it and walk element 1; re-segmenting
/// the whole `{argList body}` blob would read `{m}` as a command name and
/// leave every `body_words`-backed action (if-to-switch, switch-to-dict,
/// brace-expr, inline-variable, extract-to-datagroup) unavailable
/// in there.  tclsh 8.6/9.0 confirm this lambda really does run the
/// `if` it wraps.
#[test]
fn test_if_to_switch_offered_inside_an_apply_lambda_body() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc handler {} {\n    apply {{m} {\n        if {$m eq \"GET\"} {\n            puts get\n        } elseif {$m eq \"POST\"} {\n            puts post\n        }\n    }} $x\n}\n";
    lsp.open_ready(&uri, src);
    // Cursor on the `if` inside the lambda body.
    let actions = lsp.code_actions(&uri, range((2, 8), (2, 8)), json!([]));
    assert!(
        titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("switch")),
        "the if-to-switch refactor must be offered inside the lambda: {actions:?}"
    );
}

/// TN: a lambda body written as a **quoted** list
/// element with escapes is backslash-decoded before `apply` evaluates it,
/// so its source slice is not the script that runs — the source says `$m eq
/// \"GET\"` where the real body says `$m eq "GET"` (tclsh 8.6 / 9.0.4 both
/// run this lambda and answer `get` / `post`).  Re-parsing the slice in
/// place offers a rewrite built from text that never executes, and lands
/// its edits inside a string literal, so the descent must take only
/// `{braced}` body elements.
#[test]
fn test_no_refactor_offered_inside_an_escaped_quoted_lambda_body() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "apply {{m} \"if {$m eq \\\"GET\\\"} {return get} elseif {$m eq \\\"POST\\\"} {return post}\"} GET\n";
    lsp.open_ready(&uri, src);
    // Cursor on the `if` word of the quoted body element.
    let actions = lsp.code_actions(&uri, range((0, 12), (0, 12)), json!([]));
    assert!(
        kinds(&actions, "refactor").is_empty(),
        "an escaped quoted body element is not script at these offsets: {:?}",
        titles(&actions)
    );
}

/// TN: the lambda's *argument list* is a plain word list, not code, so a
/// cursor on it offers no control-flow refactor even when a parameter
/// happens to be spelled like a command.
#[test]
fn test_no_refactor_offered_on_the_lambda_arg_list() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "apply {{if} {\n    puts $if\n}} 1\n";
    lsp.open_ready(&uri, src);
    // Cursor on the `if` parameter name in the argument list (line 0).
    let actions = lsp.code_actions(&uri, range((0, 8), (0, 8)), json!([]));
    assert!(
        !titles(&actions)
            .iter()
            .any(|t| t.to_lowercase().contains("switch")),
        "a parameter word named `if` is not an `if` command: {actions:?}"
    );
}

/// A shown optimiser rewrite is a code action like any other
/// (`docs/design/compiler/diagnostic-policy.md` § Adapters, code actions): the
/// O101 fold of `set x [expr {1 + 2}]` is offered as a quick-fix whose edit
/// rewrites the statement, under a profile that shows it — and not under the
/// default `readability` profile, which keeps constant folding off.
#[test]
fn an_optimiser_rewrite_is_offered_as_a_quick_fix() {
    let source = "set x [expr {1 + 2}]\n";
    let fold = |actions: &Value| {
        kinds(actions, "quickfix")
            .iter()
            .any(|action| new_texts(&json!([action])).iter().any(|t| t == "set x 3"))
    };

    let mut lsp = Lsp::with_config(json!({ "optimiser": { "profile": "full" } }));
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, source);
    let actions = lsp.code_actions(&uri, range((0, 0), (0, 20)), json!(diags));
    assert!(
        fold(&actions),
        "the shown O101 rewrite is a quick-fix: {actions:?}"
    );

    let mut default = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = default.open_ready(&uri, source);
    let actions = default.code_actions(&uri, range((0, 0), (0, 20)), json!(diags));
    assert!(
        !fold(&actions),
        "`readability` keeps the fold off, so nothing offers it: {actions:?}"
    );
}

/// A fix is offered for a shown finding and for no other: a `# noqa: W100`
/// over the command leaves its line with no brace refactor, where the same
/// command without the directive offers one.
#[test]
fn no_quick_fix_for_a_finding_a_noqa_silences() {
    const BRACE: &str = "Brace expr for safety and performance";
    let mut lsp = Lsp::tcl();

    let control = unique_uri("tcl");
    let diags = lsp.open_ready(&control, "set a 1\nset y [expr $a + 1]\n");
    let actions = lsp.code_actions(&control, range((1, 0), (1, 19)), json!(diags));
    assert!(
        titles(&actions).iter().any(|t| t == BRACE),
        "the unmarked command offers the refactor: {actions:?}"
    );

    let marked = unique_uri("tcl");
    let diags = lsp.open_ready(&marked, "set a 1\n# noqa: W100\nset y [expr $a + 1]\n");
    let actions = lsp.code_actions(&marked, range((2, 0), (2, 19)), json!(diags));
    assert!(
        !titles(&actions).iter().any(|t| t == BRACE),
        "a silenced W100 offers no refactor: {actions:?}"
    );
}

/// 8.6.18 and 8.6.19 count `regexp -all {\Aa} aaa` differently, as 9.0.4 and
/// 9.0.5 do, so there the editor offers no value for it (#3839).
#[test]
fn replace_by_value_is_not_offered_where_patch_releases_differ() {
    let mut lsp = Lsp::with_config(json!({ "optimiser": { "profile": "standard" } }));
    for dialect in ["tcl8.6", "tcl9.0"] {
        let uri = unique_uri("tcl");
        let source = format!(
            "# tcl-dialect: {dialect}\n\
             puts [regexp -all {{\\Aa}} aaa]\n\
             puts [regsub -all {{\\ma}} aaa X]\n\
             puts [regexp -all a banana]\n"
        );
        let diags = lsp.open_ready(&uri, &source);
        let folds = with_code(&diags, "O129");
        let lines: Vec<_> = folds
            .iter()
            .map(|fold| fold["range"]["start"]["line"].as_u64())
            .collect();
        assert_eq!(lines, [Some(3)], "{folds:?}");

        let actions = lsp.code_actions(&uri, range((1, 0), (3, 27)), json!(folds));
        let texts = new_texts(&actions);
        assert!(texts.iter().any(|text| text == "3"), "{texts:?}");
        for value in ["1", "Xaa", "XXX"] {
            assert!(texts.iter().all(|text| text != value), "{texts:?}");
        }
    }
}
