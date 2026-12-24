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

//! Workspace `executeCommand` handlers, end-to-end against the packaged server.
//! These drive the real `workspace/executeCommand` dispatch the editors' command
//! palette entries invoke. Each declared parameter is bound positionally, so the
//! argument arrays here mirror the handler signatures exactly.

use crate::common::{Lsp, unique_uri};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn sha256_hex(text: &str) -> String {
    use std::fmt::Write as _;

    let digest = Sha256::digest(text.as_bytes());
    let mut encoded = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(&mut encoded, "{byte:02x}")
            .expect("writing a SHA-256 digest to a String cannot fail");
    }
    encoded
}

/// The `set` of `code` strings in an `applied` array.
fn applied_codes(result: &Value) -> std::collections::BTreeSet<String> {
    result
        .get("applied")
        .and_then(Value::as_array)
        .map_or_default(|arr| {
            arr.iter()
                .filter_map(|e| e.get("code").and_then(Value::as_str).map(str::to_owned))
                .collect()
        })
}

/// A result's `source` string (empty if absent).
fn source(result: &Value) -> &str {
    result.get("source").and_then(Value::as_str).unwrap_or("")
}

#[test]
fn fix_all_safe_issues_braces_a_substitution_free_expression() {
    // TP: nothing substitutes in `abs(-2)`, so `expr` receives the same
    // string braced or not — the class of repair the bulk pass exists for.
    // The assertion is on the returned *source*, not on the `applied` code
    // list, so a fix that reports itself but rewrites the wrong bytes fails.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set n [expr abs(-2)]\n");
    let result = lsp.execute_command("tcl-lsp.fixAllSafeIssues", json!([uri]));
    assert!(!result.is_null());
    assert_eq!(source(&result), "set n [expr {abs(-2)}]\n");
    assert_eq!(
        applied_codes(&result),
        std::collections::BTreeSet::from(["W100".to_owned()])
    );
}

#[test]
fn fix_all_safe_issues_leaves_a_substituted_expression_alone() {
    // FP: under C Tcl 9.0.3 this
    // program prints `5`: `$a` substitutes to the string `$x`, and `expr`
    // substitutes *that* to 3.  Bracing makes it an error, so the bulk pass
    // must not do it — the individually-named "Brace expr for safety and
    // performance" action still offers it.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set a {$x}\nset x 3\nset b 2\nputs [expr $a + $b]\n";
    lsp.open_ready(&uri, src);
    let result = lsp.execute_command("tcl-lsp.fixAllSafeIssues", json!([uri]));
    assert!(!result.is_null());
    assert_eq!(source(&result), src, "the source must come back untouched");
    assert!(!applied_codes(&result).contains("W100"), "{result:?}");
}

#[test]
fn fix_all_safe_issues_leaves_a_numeric_string_comparison_alone() {
    // FP: `expr {"1" == "01"}` is 1 (numeric coercion) and
    // `expr {"1" eq "01"}` is 0 (string comparison).  W110's advice is
    // sound; applying it unattended changes results.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "puts [expr {\"1\" == \"01\"}]\n";
    lsp.open_ready(&uri, src);
    let result = lsp.execute_command("tcl-lsp.fixAllSafeIssues", json!([uri]));
    assert!(!result.is_null());
    assert_eq!(source(&result), src);
    assert!(!applied_codes(&result).contains("W110"), "{result:?}");
}

#[test]
fn fix_all_safe_issues_reports_the_safety_class_it_applied() {
    // The `applied` entries name *why* each fix qualified, so a caller need
    // not trust the command's name for that.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set n [expr abs(-2)]\n");
    let result = lsp.execute_command("tcl-lsp.fixAllSafeIssues", json!([uri]));
    let applied = result.get("applied").and_then(Value::as_array).unwrap();
    assert_ne!(applied.as_slice(), &[] as &[serde_json::Value]);
    for entry in applied {
        assert_eq!(
            entry.get("safety").and_then(Value::as_str),
            Some("semantics-equivalent"),
            "{entry:?}"
        );
    }
}

#[test]
fn fix_all_safe_issues_respects_a_disabled_diagnostic() {
    // TN: a diagnostic the user turned off is not shown, so its fixes are
    // not applied in bulk either — W100 included, which the analyser still
    // computes because O111 reads it as a fact.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set n [expr abs(-2)]\n";
    lsp.apply_configuration_settle(
        json!({ "diagnostics": { "W100": false } }),
        &uri,
        |config| {
            config["disabled_diagnostics"]
                .as_array()
                .is_some_and(|codes| codes.iter().any(|code| code == "W100"))
        },
    );
    lsp.open_ready(&uri, src);
    let result = lsp.execute_command("tcl-lsp.fixAllSafeIssues", json!([uri]));
    assert!(!result.is_null());
    assert_eq!(source(&result), src);
}

#[test]
fn minify_strips_comments() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "# comment\nset   x    42\n\nputs $x\n");
    let result = lsp.execute_command("tcl-lsp.minifyDocument", json!([uri, false, false, false]));
    assert!(!result.is_null());
    assert!(
        !source(&result).contains("# comment"),
        "{}",
        source(&result)
    );
    assert!(source(&result).contains("set x 42"), "{}", source(&result));
    let minified = result
        .get("minifiedLength")
        .and_then(Value::as_i64)
        .unwrap();
    let original = result
        .get("originalLength")
        .and_then(Value::as_i64)
        .unwrap();
    assert!(minified < original);
}

#[test]
fn optimise_returns_optimisation_offers() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "puts [llength [list a b c]]\n");
    let result = lsp.execute_command("tcl-lsp.optimiseDocument", json!([uri, "full"]));
    assert!(!result.is_null());
    assert!(source(&result).contains("puts 3"), "{}", source(&result));
}

#[test]
fn optimise_document_preserves_set_only_tk_profile() {
    // Tk is a valid additive dialect surface, but it is intentionally absent
    // from the catalogue. The optimiser must receive its typed profile rather
    // than `None`, whose unknown-dialect fallback would offer Tcl 8.6's
    // `tailcall` rewrite for this recursive Tk script.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tk");
    lsp.open_ready_lang(&uri, "proc recurse {} { recurse }\n", "tk");
    let result = lsp.execute_command("tcl-lsp.optimiseDocument", json!([uri, "full"]));
    let codes = result
        .get("optimisations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.get("code").and_then(Value::as_str))
        .collect::<std::collections::BTreeSet<_>>();
    assert!(
        !codes.contains("O121"),
        "Tk must not offer tailcall: {result:?}"
    );
    assert!(source(&result).contains("recurse"), "{result:?}");
    assert!(!source(&result).contains("tailcall"), "{result:?}");
}

#[test]
fn optimise_document_does_not_forward_across_a_variable_trace() {
    // `tcl-lsp.optimiseDocument`
    // (`profile: "full"`) must not rewrite this to `puts 5`, dropping the
    // `trace add variable` read-handler's `puts "trace fired"` side effect —
    // and, for a write trace, the literal text at the `set` isn't even
    // guaranteed to be the runtime value. tclsh: prints "trace fired" then
    // "5" — the read of `$x` must survive as a real runtime variable access
    // so the trace keeps firing.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc onread {name1 name2 op} {\n    puts \"trace fired\"\n}\nproc setup {} {\n    trace add variable ::x read onread\n}\nsetup\nset x 5\nputs $x\n";
    lsp.open_ready(&uri, src);
    let result = lsp.execute_command("tcl-lsp.optimiseDocument", json!([uri, "full"]));
    assert!(!result.is_null());
    assert!(
        source(&result).contains("puts $x"),
        "trace-guarded read must survive the optimiser unchanged, got: {}",
        source(&result)
    );
}

#[test]
fn optimise_document_does_not_eliminate_a_branch_guarded_by_a_cross_procedural_trace() {
    // O107 (unreachable-code elimination): SCCP must account for variable
    // traces, or it would prove `if {$x}` constant
    // (`x` is `1` at every call) and O107 would delete the "unreachable" `else`
    // body's `puts no` — silently losing the trace-firing read of `$x` the
    // same way the O102 forward above did, but through the DCE path
    // instead. The trace is installed by a *called* proc (`setup`), not
    // lexically between the `set` and the `if`, so only the whole-module
    // `Module::traced_variables` fact (not a same-function scan) catches
    // it. tclsh: prints "trace fired" then "yes" — `else { puts no }` never
    // runs, but the compiler cannot prove that statically, so it must
    // survive in the rewritten source.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc onread {name1 name2 op} {\n    puts \"trace fired\"\n}\nproc setup {} {\n    trace add variable ::x read onread\n}\nset x 1\nsetup\nif {$x} {\n    puts yes\n} else {\n    puts no\n}\n";
    lsp.open_ready(&uri, src);
    let result = lsp.execute_command("tcl-lsp.optimiseDocument", json!([uri, "full"]));
    assert!(!result.is_null());
    assert!(
        source(&result).contains("puts no"),
        "trace-guarded else branch must survive the optimiser unchanged, got: {}",
        source(&result)
    );
    let fired_o107 = result
        .get("optimisations")
        .and_then(Value::as_array)
        .is_some_and(|arr| arr.iter().any(|o| o.get("code") == Some(&json!("O107"))));
    assert!(!fired_o107, "expected no O107, got: {result:?}");
}

#[test]
fn minify_preserves_switch_hash_pattern_arm() {
    // A braced `switch` case list is a Tcl LIST, not a script —
    // `#` is an ordinary pattern there, never a comment.  tclsh 9.0.4:
    // `switch # { # {puts matched} default {puts default} }` prints
    // `matched`; the minifier must not delete the `#` arm and print
    // `default` instead.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "switch # {\n    # {puts matched}\n    default {puts default}\n}\n";
    lsp.open_ready(&uri, src);
    let result = lsp.execute_command("tcl-lsp.minifyDocument", json!([uri, false, false, false]));
    assert!(!result.is_null());
    let out = source(&result);
    assert!(
        out.contains("# {puts matched}"),
        "the `#` arm must survive: {out}"
    );
    assert!(out.contains("default {puts default}"), "{out}");
}

#[test]
fn minify_default_tier_adds_no_alias_variables() {
    // The default tier must stay frame-transparent — template
    // deduplication must not inject a `set a {…}` preamble that clobbers
    // any live variable `a` (observable via `puts [set a]`, traces, and
    // `info vars`).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "puts \"very long dynamic value $x here\"\nputs \"very long dynamic value $x here\"\nputs \"very long dynamic value $x here\"\nputs [set a]\n";
    lsp.open_ready(&uri, src);
    let result = lsp.execute_command("tcl-lsp.minifyDocument", json!([uri, false, false, false]));
    assert!(!result.is_null());
    let out = source(&result);
    assert!(!out.contains("subst"), "no template aliasing: {out}");
    assert!(!out.starts_with("set "), "no alias preamble: {out}");
    assert!(out.contains("puts [set a]"), "{out}");
}

#[test]
fn minify_compact_preserves_public_proc_names_and_array_keys() {
    // Non-isolated compact must keep procedure names (public
    // command identities — `info procs`, `rename`, external callers) and
    // never rewrite array member keys (Tcl data — `array get` observes
    // them).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc longprocedure {} {\n    set arr(longmember) 1\n    return [array get arr]\n}\nputs [info procs longprocedure]\nputs [longprocedure]\n";
    lsp.open_ready(&uri, src);
    let result = lsp.execute_command("tcl-lsp.minifyDocument", json!([uri, true, false, false]));
    assert!(!result.is_null());
    let out = source(&result);
    assert!(out.contains("proc longprocedure"), "{out}");
    assert!(out.contains("info procs longprocedure"), "{out}");
    assert!(out.contains("arr(longmember)"), "{out}");
}

#[test]
fn minify_preserves_switch_braced_quoted_pattern_closers() {
    // A braced `{a b}` / quoted `"c d"` pattern's end must not be derived
    // one char short, or the minifier drops the closing `}` / `"` and
    // re-emits a truncated, unbalanced pattern. The minified document must
    // keep both patterns intact and stay balanced.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src =
        "switch $x {\n  {a b} { puts one }\n  \"c d\" { puts two }\n  default { puts def }\n}\n";
    lsp.open_ready(&uri, src);
    let result = lsp.execute_command("tcl-lsp.minifyDocument", json!([uri, false, false, false]));
    assert!(!result.is_null());
    let out = source(&result);
    assert!(out.contains("{a b}"), "{out}");
    assert!(out.contains("\"c d\""), "{out}");
    assert_eq!(out.matches('{').count(), out.matches('}').count(), "{out}");
}

#[test]
fn describe_event_known() {
    let mut lsp = Lsp::tcl();
    let data = lsp.execute_command("tcl-lsp.describeIruleEvent", json!(["HTTP_REQUEST"]));
    assert_eq!(data.get("known"), Some(&Value::Bool(true)));
    assert!(
        data.get("validCommandCount")
            .and_then(Value::as_i64)
            .unwrap()
            >= 1
    );
}

#[test]
fn describe_event_unknown() {
    let mut lsp = Lsp::tcl();
    let data = lsp.execute_command("tcl-lsp.describeIruleEvent", json!(["NOT_A_REAL_EVENT"]));
    assert_eq!(data.get("known"), Some(&Value::Bool(false)));
    assert_eq!(
        data.get("validCommandCount").and_then(Value::as_i64),
        Some(0)
    );
}

#[test]
fn describe_command() {
    let mut lsp = Lsp::tcl();
    let data = lsp.execute_command("tcl-lsp.describeIruleCommand", json!(["HTTP::uri"]));
    assert_eq!(data.get("found"), Some(&Value::Bool(true)));
    assert_eq!(
        data.get("command").and_then(Value::as_str),
        Some("HTTP::uri")
    );
}

#[test]
fn list_irule_events_nonempty() {
    let mut lsp = Lsp::tcl();
    let data = lsp.execute_command("tcl-lsp.listIruleEvents", json!([]));
    let events: Vec<&str> = data
        .get("events")
        .and_then(Value::as_array)
        .map_or_default(|a| a.iter().filter_map(Value::as_str).collect());
    assert!(events.contains(&"HTTP_REQUEST"), "{events:?}");
}

#[test]
fn diagram_extracts_irule_events() {
    let mut lsp = Lsp::tcl();
    let source = "proc helper {x} {\n    if {$x} { return ok }\n}\nwhen HTTP_REQUEST {\n    if {[HTTP::uri] eq \"/\"} { pool web }\n}\n";
    let result = lsp.execute_command("tcl-lsp.diagramData", json!([source]));
    assert!(!result.is_null());
    let names: Vec<&str> = result
        .get("events")
        .and_then(Value::as_array)
        .map_or_default(|a| {
            a.iter()
                .filter_map(|e| e.get("name").and_then(Value::as_str))
                .collect()
        });
    assert!(names.contains(&"HTTP_REQUEST"), "{names:?}");
    let event = result["events"]
        .as_array()
        .and_then(|events| events.first())
        .expect("event payload");
    assert!(event.get("priority").is_some(), "{event}");
    assert!(
        event.get("multiplicity").and_then(Value::as_str).is_some(),
        "{event}"
    );
    assert!(
        event["flow"]
            .as_array()
            .is_some_and(|flow| !flow.is_empty()),
        "{event}"
    );
    let procedures = result["procedures"].as_array().expect("procedures payload");
    assert_eq!(procedures.len(), 1, "{procedures:?}");
    assert_eq!(procedures[0]["name"], "helper");
    assert_eq!(procedures[0]["params"], json!(["x"]));
    assert!(
        procedures[0]["flow"]
            .as_array()
            .is_some_and(|flow| !flow.is_empty())
    );
}

#[test]
fn diagram_data_serialises_completion_contract_for_clients() {
    let mut lsp = Lsp::tcl();
    let source = r"
        proc paths {} {
            return stop
            set after [clock seconds]
        }
    ";
    let result = lsp.execute_command("tcl-lsp.diagramData", json!([source]));
    let return_node = &result["procedures"][0]["flow"][0];
    assert_eq!(return_node["kind"], "return", "{result}");
    assert_eq!(return_node["completion"], "return", "{result}");
}

// -- TestXcTranslation ---------------------------------------------------

/// A pool selection, a redirect, and a construct with no XC equivalent, so
/// one fixture exercises both output documents and the coverage summary.
const XC_IRULE: &str = r#"when HTTP_REQUEST {
    if { [HTTP::uri] starts_with "/api" } {
        pool api_pool
    }
    if { [HTTP::host] eq "old.example.com" } {
        HTTP::redirect "https://new.example.com[HTTP::uri]"
    }
}
"#;

#[test]
fn xc_translate_returns_terraform_and_json_documents() {
    // The command the palette entry, the JetBrains action, and `@irule /xc`
    // all send.  Both documents the clients open must be present, and the
    // Terraform must carry the translated pool rather than just a header.
    let mut lsp = Lsp::tcl();
    let result = lsp.execute_command("tcl-lsp.xcTranslate", json!([XC_IRULE, "both"]));
    assert!(!result.is_null(), "xcTranslate must be dispatched");
    assert!(result.get("error").is_none(), "{result}");

    let terraform = result["terraform"].as_str().expect("terraform HCL");
    assert!(terraform.contains("volterra_origin_pool"), "{terraform}");
    assert!(terraform.contains("api_pool"), "{terraform}");

    let json_api = result["json_api"].as_object().expect("ves.io JSON");
    assert!(!json_api.is_empty(), "{result}");

    assert!(result["coverage_pct"].as_f64().is_some(), "{result}");
    assert!(
        result["translatable_count"].as_u64().unwrap_or(0) > 0,
        "{result}"
    );
    assert!(
        result["untranslatable_count"].as_u64().is_some(),
        "{result}"
    );
}

#[test]
fn xc_translate_items_are_status_tagged() {
    // `@irule /xc` filters `items` by `status` client-side to render the
    // untranslatable and advisory sections.
    let mut lsp = Lsp::tcl();
    let result = lsp.execute_command("tcl-lsp.xcTranslate", json!([XC_IRULE, "both"]));
    let items = result["items"].as_array().expect("items array");
    assert!(!items.is_empty(), "{result}");
    for item in items {
        assert!(
            item.get("status").and_then(Value::as_str).is_some(),
            "{item}"
        );
        assert!(
            item.get("command").and_then(Value::as_str).is_some(),
            "{item}"
        );
    }
    assert!(
        items.iter().any(|i| i["status"] == "translated"),
        "{result}"
    );
}

#[test]
fn minimize_diagnostic_shrinks_to_the_lines_that_still_report_it() {
    // Eight lines, six of which independently raise W211 "set but never
    // used". A working reducer keeps one and drops the rest, so a result that
    // is merely non-empty would not prove anything.
    let mut lsp = Lsp::tcl();
    let uri = "file:///minimize.tcl";
    let source = "set a 1\nset b 2\nset c 3\nproc p {} {\n    set unused 1\n}\nset d 4\nset e 5\n";
    lsp.open_ready(uri, source);

    let result = lsp.execute_command("tcl-lsp.minimizeDiagnostic", json!([uri, "W211"]));
    assert!(!result.is_null(), "no reproducer for W211");
    assert_eq!(result["code"], Value::from("W211"), "{result}");

    let original = result["originalLines"].as_u64().expect("originalLines");
    let reduced = result["reducedLines"].as_u64().expect("reducedLines");
    assert_eq!(original, 8, "{result}");
    assert!(
        reduced < original,
        "nothing was removed from an eight-line document: {result}"
    );

    // The reproducer has to stand on its own, which is the whole point.
    assert_eq!(result["reproduces"], Value::Bool(true), "{result}");
    let minimal = result["source"].as_str().expect("source");
    assert!(minimal.contains("set "), "{minimal:?}");
    assert_eq!(
        minimal.lines().count() as u64,
        reduced,
        "reducedLines disagrees with the source it describes: {result}"
    );

    // Line-based shrinking only, so the identifiers are the reporter's own.
    assert_eq!(result["renamed"], Value::Bool(false), "{result}");
}

#[test]
fn minimize_diagnostic_is_null_for_a_code_the_document_does_not_report() {
    // Returning the whole document as its own "reproducer" would be worse
    // than saying there is nothing to minimise.
    let mut lsp = Lsp::tcl();
    let uri = "file:///minimize_absent.tcl";
    lsp.open_ready(uri, "set x 1\n");
    let result = lsp.execute_command("tcl-lsp.minimizeDiagnostic", json!([uri, "W999"]));
    assert!(result.is_null(), "{result}");
}

#[test]
fn xc_translate_console_format_returns_pasteable_documents() {
    // The Console edits one object at a time, so each document has to stand
    // alone: `{metadata, spec}` as the object's create request takes it, with
    // none of the bundle's other keys riding along.
    let mut lsp = Lsp::tcl();
    let result = lsp.execute_command("tcl-lsp.xcTranslate", json!([XC_IRULE, "console"]));
    assert!(!result.is_null(), "{result}");
    let objects = result["console_objects"]
        .as_array()
        .expect("console_objects array");
    assert!(!objects.is_empty(), "{result}");

    let types: Vec<&str> = objects
        .iter()
        .filter_map(|o| o["object_type"].as_str())
        .collect();
    assert!(types.contains(&"http_loadbalancer"), "{types:?}");
    assert!(types.contains(&"origin_pool"), "{types:?}");

    for object in objects {
        let document = object["document"].as_object().expect("document");
        let mut keys: Vec<&str> = document.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["metadata", "spec"], "{object}");
        assert_eq!(document["metadata"]["name"], object["name"], "{object}");
    }

    // The two bundled renderings stay out of this format.
    assert!(result.get("terraform").is_none(), "{result}");
    assert!(result.get("json_api").is_none(), "{result}");
}

#[test]
fn xc_translate_honours_the_output_format_argument() {
    let mut lsp = Lsp::tcl();
    let result = lsp.execute_command("tcl-lsp.xcTranslate", json!([XC_IRULE, "terraform"]));
    assert!(result.get("terraform").is_some(), "{result}");
    assert!(result.get("json_api").is_none(), "{result}");
}

#[test]
fn xc_translate_is_null_for_blank_source() {
    // Nothing to translate is `null`, not an error object — the editors
    // refuse an empty buffer before they ever send the command.
    let mut lsp = Lsp::tcl();
    let result = lsp.execute_command("tcl-lsp.xcTranslate", json!(["   \n"]));
    assert!(result.is_null(), "{result}");
}

#[test]
fn effective_config_shape() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 1\n");
    let data = lsp.execute_command("tcl-lsp.getEffectiveConfig", json!([uri]));
    assert!(data.is_object());
    assert!(data.get("dialect").is_some());
}

#[test]
fn tk_preview_analyses_the_open_versioned_document() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        r"package require Tk
ttk::frame .main \
    -padding 8
ttk::button .main.ok -text {Save changes}
grid .main.ok -row 0 -column 0 -sticky ew
",
    );

    let result = lsp.execute_command("tcl-lsp.tkPreview", json!([{ "uri": uri, "version": 1 }]));
    assert_eq!(result["schema_version"], 1, "{result}");
    assert_eq!(result["document_uri"], uri, "{result}");
    assert_eq!(result["document_version"], 1, "{result}");
    assert_eq!(result["widget_count"], 3, "root plus two widgets: {result}");
    assert_eq!(result["root"]["path"], ".", "{result}");
    assert_eq!(result["root"]["children"][0]["path"], ".main", "{result}");
    assert_eq!(
        result["root"]["children"][0]["children"][0]["path"], ".main.ok",
        "{result}"
    );
}

#[test]
fn tk_preview_rejects_an_unversioned_source_copy() {
    let mut lsp = Lsp::tcl();
    let result = lsp.execute_command(
        "tcl-lsp.tkPreview",
        json!(["package require Tk\nbutton .run -command dangerous"]),
    );
    assert!(
        result.is_null(),
        "preview accepts only an open-document URI request: {result}"
    );
}

#[test]
fn tk_preview_rejects_a_stale_requested_version() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "package require Tk\nframe .current\n");

    let response = lsp.request_response(
        "workspace/executeCommand",
        json!({
            "command": "tcl-lsp.tkPreview",
            "arguments": [{ "uri": uri, "version": 0 }],
        }),
        std::time::Duration::from_secs(10),
    );
    assert_eq!(response["error"]["code"], -32801, "{response}");
}

#[test]
fn tk_preview_rejects_a_non_integer_requested_version() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "package require Tk\nframe .current\n");

    for version in [json!("1"), json!(1.5), json!(i64::from(i32::MAX) + 1)] {
        let response = lsp.request_response(
            "workspace/executeCommand",
            json!({
                "command": "tcl-lsp.tkPreview",
                "arguments": [{ "uri": uri, "version": version }],
            }),
            std::time::Duration::from_secs(10),
        );
        assert_eq!(response["error"]["code"], -32602, "{response}");
    }
}

#[test]
fn tk_preview_accepts_only_the_requested_document_fingerprint() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "package require Tk\nframe .current\n";
    let fingerprint = sha256_hex(source);
    lsp.open_ready(&uri, source);

    let result = lsp.execute_command(
        "tcl-lsp.tkPreview",
        json!([{ "uri": uri, "document_sha256": fingerprint }]),
    );
    assert_eq!(result["document_sha256"], fingerprint, "{result}");

    let response = lsp.request_response(
        "workspace/executeCommand",
        json!({
            "command": "tcl-lsp.tkPreview",
            "arguments": [{
                "uri": uri,
                "document_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            }],
        }),
        std::time::Duration::from_secs(10),
    );
    assert_eq!(response["error"]["code"], -32801, "{response}");
}

#[test]
fn tk_preview_fingerprints_the_editors_raw_line_endings() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "package require Tk\rframe .current\r";
    let fingerprint = sha256_hex(source);
    lsp.open_ready(&uri, source);

    let result = lsp.execute_command(
        "tcl-lsp.tkPreview",
        json!([{ "uri": uri, "document_sha256": fingerprint }]),
    );
    assert_eq!(result["document_sha256"], fingerprint, "{result}");
    assert_eq!(
        result["root"]["children"][0]["path"], ".current",
        "{result}"
    );
}

const ADVERTISED_COMMANDS: &[&str] = &[
    "tcl-lsp.minifyDocument",
    "tcl-lsp.captureDocumentSourceContext",
    "tcl-lsp.validateDocumentSourceContext",
    "tcl-lsp.validateDocumentTransform",
    "tcl-lsp.optimiseDocument",
    "tcl-lsp.unminifyError",
    "tcl-lsp.describeIruleEvent",
    "tcl-lsp.describeIruleCommand",
    "tcl-lsp.listIruleEvents",
    "tcl-lsp.diagramData",
    "tcl-lsp.xcTranslate",
    "tcl-lsp.xcTranslateDocument",
    "tcl-lsp.listRules",
    "tcl-lsp.extractRule",
    "tcl-lsp.writeRuleBack",
    "tcl-lsp.extractLinkedObjects",
    "tcl-lsp.bigipCleanup",
    "tcl-lsp.minimizeDiagnostic",
    "tcl-lsp.renamePartition",
    "tcl-lsp.currentDiagnostics",
    "tcl-lsp.validateDiagnosticPublication",
    "tcl-lsp.proposalDiagnostics",
    "tcl-lsp.getEffectiveConfig",
    "tcl-lsp.generateIssueReport",
    "tcl-lsp.fixAllSafeIssues",
    "tcl-lsp.listSubcommands",
    "tcl-lsp.insertPackageRequire",
    "tcl-lsp.listKnownPackages",
    "tcl-lsp.suggestPackagesForSymbol",
    "tcl-lsp.exportConfig",
    "tcl-lsp.listTclInstallations",
    "tcl-lsp.listDialects",
    "tcl-lsp.setDialect",
    "tcl-lsp.setSessionDialectOverride",
    "tcl-lsp.setDocumentDialectOverride",
    "tcl-lsp.studioSource",
    "tcl-lsp.compilerExplorer",
    "tcl-lsp.compilerExplorerView",
    "tcl-lsp.tkPreview",
    "tcl-lsp.ilxReferences",
];

#[test]
fn core_commands_are_advertised() {
    let lsp = Lsp::tcl();
    let commands = &lsp.initialize_result()["capabilities"]["executeCommandProvider"]["commands"];
    assert_eq!(commands, &json!(ADVERTISED_COMMANDS));
}

#[test]
fn unsupported_execute_command_names_return_null() {
    let mut lsp = Lsp::tcl();
    for command in [
        "tcl-lsp.showReferences",
        "tcl-lsp.searchHelp",
        "tcl-lsp.listIRuleEvents",
    ] {
        let response = lsp.request_response(
            "workspace/executeCommand",
            json!({ "command": command, "arguments": [] }),
            std::time::Duration::from_secs(10),
        );
        assert_eq!(response.get("result"), Some(&Value::Null), "{response}");
    }
}

#[test]
fn minify_compact_reports_naming_refusal_and_preserves_result() {
    // Review N15 and decision 2026-10-22T13:17Z preserve the unsupported
    // public-name refusal. Isolation cannot authorize a partial rename.
    // The added puts makes the old callable fixture's result observable to C Tcl.
    let original_source =
        "proc addNumbers {a b} { return [expr {$a + $b}] }\nputs [addNumbers 1 2]\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, original_source);
    let result = lsp.execute_command("tcl-lsp.minifyDocument", json!([uri, true, false, true]));
    assert!(!result.is_null());
    let minified = result
        .get("minifiedLength")
        .and_then(Value::as_i64)
        .unwrap();
    let original = result
        .get("originalLength")
        .and_then(Value::as_i64)
        .unwrap();
    assert!(minified < original);
    assert_eq!(
        source(&result),
        "proc addNumbers {a b} {return [expr {$a+$b}]};puts [addNumbers 1 2]"
    );
    assert!(
        result["refusals"]
            .as_array()
            .expect("typed refusals")
            .iter()
            .any(|refusal| refusal["code"] == "missing-alpha-rename-contract")
    );
    let encoded = result["symbolMap"].as_str().expect("lossless symbol map");
    let symbol_map = tcl_ide_format::minify::SymbolMap::parse_structured(encoded)
        .expect("valid complete lossless symbol map");
    assert_eq!(
        symbol_map.format(),
        encoded,
        "the map retains its complete report"
    );
    assert!(symbol_map.procs.is_empty(), "{symbol_map:?}");
    assert!(symbol_map.variables.is_empty(), "{symbol_map:?}");
    for version in [tcl_dialect::TclVersion::V8_6, tcl_dialect::TclVersion::V9_0] {
        if let Some(oracle) = tcl_test_support::witness_tclsh(version) {
            let before = tcl_test_support::run_script(&oracle.path, original_source.as_bytes())
                .expect("original command fixture execution");
            let after = tcl_test_support::run_script(&oracle.path, source(&result).as_bytes())
                .expect("actual server minified source execution");
            assert!(before.success() && after.success(), "{result}");
            assert_eq!(before.stdout, b"3\n");
            assert_eq!(after.stdout, before.stdout);
            assert_eq!(after.stderr, before.stderr);
        }
    }
}

#[test]
fn list_subcommands_shape() {
    let mut lsp = Lsp::tcl();
    let data = lsp.execute_command("tcl-lsp.listSubcommands", json!(["string"]));
    assert_eq!(data.get("command").and_then(Value::as_str), Some("string"));
    let names: std::collections::BTreeSet<&str> = data
        .get("subcommands")
        .and_then(Value::as_array)
        .map_or_default(|a| {
            a.iter()
                .filter_map(|s| s.get("name").and_then(Value::as_str))
                .collect()
        });
    for expected in ["length", "range", "map"] {
        assert!(
            names.contains(expected),
            "missing {expected:?} in {names:?}"
        );
    }
}

#[test]
fn list_subcommands_unknown_is_empty() {
    let mut lsp = Lsp::tcl();
    let data = lsp.execute_command(
        "tcl-lsp.listSubcommands",
        json!(["definitely_not_a_command_zzz"]),
    );
    assert_eq!(
        data.get("subcommands").and_then(Value::as_array),
        Some(&Vec::new())
    );
}

#[test]
fn list_known_packages_shape() {
    let mut lsp = Lsp::tcl();
    let data = lsp.execute_command("tcl-lsp.listKnownPackages", json!([]));
    assert!(data.get("packages").is_some_and(Value::is_array), "{data}");
}

#[test]
fn suggest_packages_for_symbol_shape() {
    let mut lsp = Lsp::tcl();
    let data = lsp.execute_command("tcl-lsp.suggestPackagesForSymbol", json!(["json::write"]));
    assert_eq!(
        data.get("symbol").and_then(Value::as_str),
        Some("json::write")
    );
    assert!(
        data.get("suggestions").is_some_and(Value::is_array),
        "{data}"
    );
}

#[test]
fn export_config_writes_a_file() {
    let mut lsp = Lsp::tcl();
    let data = lsp.execute_command("tcl-lsp.exportConfig", json!([]));
    assert_eq!(data.get("success"), Some(&Value::Bool(true)));
    let path = data.get("path").and_then(Value::as_str).unwrap_or("");
    assert!(!path.is_empty(), "{data}");
}

/// #2366: the command builds its passes from the document's stub
/// declarations, as the published diagnostics do: an inline `-frame own`
/// stub, and for a file the nearest `<dialect>.tcl.stubs` sidecar, keep the
/// local the branch folds on. A stub that states no frame still widens.
#[test]
fn optimise_document_reads_the_documents_stub_declarations() {
    let body = "proc p {} {\n    set g 5\n    db_query {select 1}\n    \
                if {$g == 5} {puts five} else {puts other}\n}\np\n";
    let block = |flags: &str| {
        format!(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub db_query {{sql}}{flags}\n\
             # tcl-lsp: stubs-end\n{body}"
        )
    };
    let mut lsp = Lsp::tcl();
    for (flags, folds) in [(" -frame own", true), ("", false)] {
        let uri = unique_uri("tcl");
        lsp.open_ready_lang(&uri, &block(flags), "tcl8.6");
        let result = lsp.execute_command("tcl-lsp.optimiseDocument", json!([uri, "full"]));
        assert_eq!(!source(&result).contains("puts other"), folds, "{result:?}");
    }

    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-opt-stub-sidecar-{}-{}",
        std::process::id(),
        line!()
    ));
    std::fs::create_dir_all(&root).expect("workspace root");
    std::fs::write(
        root.join("tcl8.6.tcl.stubs"),
        "stub db_query {sql} -frame own\n",
    )
    .expect("sidecar");
    let path = root.join("case.tcl");
    std::fs::write(&path, body).expect("document");
    let mut lsp = Lsp::at_workspace_root(&root);
    let uri = format!("file://{}", path.to_string_lossy());
    lsp.open_ready_lang(&uri, body, "tcl8.6");
    let result = lsp.execute_command("tcl-lsp.optimiseDocument", json!([uri, "full"]));
    std::fs::remove_dir_all(&root).ok();
    assert!(source(&result).contains("puts five"), "{result:?}");
    assert!(!source(&result).contains("puts other"), "{result:?}");
}
