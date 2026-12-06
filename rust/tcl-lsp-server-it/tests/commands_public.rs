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

#![recursion_limit = "256"]

use tcl_lsp_server_it::readonly_reports_support as support;

use support::Session;

async fn execute(
    session: &mut Session,
    command: &str,
    arguments: serde_json::Value,
) -> serde_json::Value {
    let response = session
        .request(
            "workspace/executeCommand",
            serde_json::json!({"command": command, "arguments": arguments}),
        )
        .await;
    assert!(response.get("error").is_none(), "{command}: {response}");
    response
        .get("result")
        .cloned()
        .unwrap_or(serde_json::Value::Null)
}

fn uri(name: &str) -> String {
    format!("file:///commands-public-{name}.tcl")
}

#[tokio::test]
async fn tk_preview_checks_version_and_raw_document_fingerprint() {
    let mut session = Session::start().await;
    let uri = uri("tk-preview-options");
    session
        .open(&uri, "button .hello -text Hello\r", "tcl8.6")
        .await;
    let digest = "993b90435f942dae1e26a99a89820a3dbaf0be6122bf0cab3a5887d3399cb7fa";
    let preview = execute(
        &mut session,
        "tcl-lsp.tkPreview",
        serde_json::json!([{ "uri": uri, "version": 1, "document_sha256": digest.to_uppercase() }]),
    )
    .await;
    assert_eq!(preview["document_uri"], uri);
    assert_eq!(preview["document_version"], 1);
    assert_eq!(preview["document_sha256"], digest);

    for (args, code, message) in [
        (
            serde_json::json!([{ "uri": uri, "version": 2_147_483_648_i64 }]),
            -32602,
            "Tk preview version must be a 32-bit integer",
        ),
        (
            serde_json::json!([{ "uri": uri, "document_sha256": false }]),
            -32602,
            "Tk preview document_sha256 must be a string",
        ),
        (
            serde_json::json!([{ "uri": uri, "document_sha256": "bad" }]),
            -32602,
            "Tk preview document_sha256 must be a SHA-256 hex digest",
        ),
        (
            serde_json::json!([{ "uri": uri, "document_sha256": "0".repeat(64) }]),
            -32801,
            "Tk preview requested document text differs from the open snapshot",
        ),
    ] {
        let response = session
            .request(
                "workspace/executeCommand",
                serde_json::json!({"command": "tcl-lsp.tkPreview", "arguments": args}),
            )
            .await;
        assert_eq!(response["error"]["code"], code, "{response}");
        assert_eq!(response["error"]["message"], message, "{response}");
    }
    session.stop().await;
}

#[tokio::test]
async fn compiler_explorer_commands_check_the_open_source_revision() {
    let mut session = Session::start().await;
    let uri = uri("explorer-source-revision");
    let source = "set answer 42\nputs $answer\n";
    session.open(&uri, source, "tcl8.6").await;
    let owner = serde_json::json!({ "uri": uri, "version": 1 });
    let full_request = serde_json::json!([source, "tcl8.6", owner]);
    let view_request = serde_json::json!([source, "tcl8.6", "ir", owner]);
    let full = execute(
        &mut session,
        "tcl-lsp.compilerExplorer",
        full_request.clone(),
    )
    .await;
    assert!(full.is_object() && full.get("error").is_none(), "{full}");
    let view = execute(
        &mut session,
        "tcl-lsp.compilerExplorerView",
        view_request.clone(),
    )
    .await;
    assert_eq!(view["view"], "ir", "{view}");
    assert!(view["lines"].is_array(), "{view}");

    let standalone_view = execute(
        &mut session,
        "tcl-lsp.compilerExplorerView",
        serde_json::json!([source, "tcl8.6", "ir"]),
    )
    .await;
    assert_eq!(standalone_view, view);

    session
        .notify(
            "textDocument/didChange",
            serde_json::json!({
                "textDocument": {"uri": uri, "version": 2},
                "contentChanges": [{"text": "set answer 43\nputs $answer\n"}],
            }),
        )
        .await;
    session
        .wait_for_message("version 2 Explorer source", |message| {
            message["method"] == "textDocument/publishDiagnostics"
                && message["params"]["uri"] == uri
                && message["params"]["version"] == 2
        })
        .await;
    for (command, arguments) in [
        ("tcl-lsp.compilerExplorer", full_request),
        ("tcl-lsp.compilerExplorerView", view_request),
    ] {
        let stale = execute(&mut session, command, arguments).await;
        assert_eq!(
            stale["error"], "compiler explorer source document is stale or unavailable",
            "{command}: {stale}"
        );
    }
    session.stop().await;
}

#[tokio::test]
async fn public_irule_command_queries_preserve_case_and_literal_input() {
    let mut session = Session::start().await;
    let found = execute(
        &mut session,
        "tcl-lsp.describeIruleCommand",
        serde_json::json!(["HTTP::header"]),
    )
    .await;
    let differently_cased = execute(
        &mut session,
        "tcl-lsp.describeIruleCommand",
        serde_json::json!(["http::HEADER"]),
    )
    .await;
    assert_eq!(found["found"], true);
    assert_eq!(differently_cased["found"], true);
    assert_eq!(differently_cased["command"], found["command"]);

    for name in ["", " HTTP::header", "HTTP::header ", "oo::configurable"] {
        let result = execute(
            &mut session,
            "tcl-lsp.describeIruleCommand",
            serde_json::json!([name]),
        )
        .await;
        assert_eq!(result["found"], false, "{name:?}: {result}");
        assert_eq!(result["command"], name);
    }
    session.stop().await;
}

#[tokio::test]
async fn public_irule_event_queries_return_known_and_unknown_results() {
    let mut session = Session::start().await;
    let known = execute(
        &mut session,
        "tcl-lsp.describeIruleEvent",
        serde_json::json!(["HTTP_REQUEST"]),
    )
    .await;
    assert_eq!(known["known"], true);
    assert!(known["validCommandCount"].as_u64().unwrap() > 0);
    let unknown = execute(
        &mut session,
        "tcl-lsp.describeIruleEvent",
        serde_json::json!(["NOPE_EVENT"]),
    )
    .await;
    assert_eq!(unknown["known"], false);
    assert_eq!(unknown["validCommandCount"], 0);

    let events = execute(
        &mut session,
        "tcl-lsp.listIruleEvents",
        serde_json::json!([]),
    )
    .await;
    let names: Vec<_> = events["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    assert!(names.contains(&"HTTP_REQUEST"));
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted);
    session.stop().await;
}

#[tokio::test]
async fn public_subcommand_query_returns_sorted_registry_rows() {
    let mut session = Session::start().await;
    let result = execute(
        &mut session,
        "tcl-lsp.listSubcommands",
        serde_json::json!(["string"]),
    )
    .await;
    assert_eq!(result["command"], "string");
    let rows = result["subcommands"].as_array().unwrap();
    let names: Vec<_> = rows.iter().filter_map(|row| row["name"].as_str()).collect();
    assert!(names.contains(&"length"));
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted);
    session.stop().await;
}

#[tokio::test]
async fn diagram_data_command_returns_structured_event_flow() {
    let mut session = Session::start().await;
    let source = "when HTTP_REQUEST {\n}\nwhen CLIENT_ACCEPTED {\n}\n";
    let result = execute(
        &mut session,
        "tcl-lsp.diagramData",
        serde_json::json!([source]),
    )
    .await;
    let events: Vec<_> = result["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|event| event["name"].as_str())
        .collect();
    assert!(events.contains(&"HTTP_REQUEST"), "{events:?}");
    assert!(events.contains(&"CLIENT_ACCEPTED"), "{events:?}");
    assert!(result["procedures"].is_array());
    let missing = execute(&mut session, "tcl-lsp.diagramData", serde_json::json!([])).await;
    assert!(missing.is_null());
    session.stop().await;
}

#[tokio::test]
async fn fix_all_command_applies_only_unsuppressed_safe_fixes() {
    let mut session = Session::start().await;
    let plain_uri = uri("fix-plain");
    let plain = "set n [expr abs(-2)]\n";
    session.open(&plain_uri, plain, "tcl8.6").await;
    let fixed = execute(
        &mut session,
        "tcl-lsp.fixAllSafeIssues",
        serde_json::json!([plain_uri]),
    )
    .await;
    assert_eq!(fixed["source"], "set n [expr {abs(-2)}]\n");

    let noqa_uri = uri("fix-noqa");
    let noqa = "# noqa: W100\nset n [expr abs(-2)]\n";
    session.open(&noqa_uri, noqa, "tcl8.6").await;
    let unchanged = execute(
        &mut session,
        "tcl-lsp.fixAllSafeIssues",
        serde_json::json!([noqa_uri]),
    )
    .await;
    assert_eq!(unchanged["source"], noqa);
    session.stop().await;
}

#[tokio::test]
async fn minify_commands_return_source_and_compact_symbol_maps() {
    let mut session = Session::start().await;
    let plain_uri = uri("minify-plain");
    session.open(&plain_uri, "# c\nputs   hi\n", "tcl8.6").await;
    let plain = execute(
        &mut session,
        "tcl-lsp.minifyDocument",
        serde_json::json!([plain_uri, false, false, false]),
    )
    .await;
    assert_eq!(plain["source"], "puts hi");
    assert_eq!(plain["minifiedLength"], 7);
    assert!(plain.get("symbolMap").is_none());

    let compact_uri = uri("minify-compact");
    session
        .open(
            &compact_uri,
            "proc greet {name} {\n    return $name\n}\n",
            "tcl8.6",
        )
        .await;
    let compact = execute(
        &mut session,
        "tcl-lsp.minifyDocument",
        serde_json::json!([compact_uri, true, false, false]),
    )
    .await;
    assert_eq!(compact["source"], "proc greet {a} {return $a}");
    assert!(compact["symbolMap"].as_str().unwrap().contains("a <- name"));
    assert_eq!(compact["refusals"], serde_json::json!([]));

    let missing = execute(
        &mut session,
        "tcl-lsp.minifyDocument",
        serde_json::json!([]),
    )
    .await;
    assert!(missing.is_null());
    session.stop().await;
}

#[tokio::test]
async fn optimise_document_uses_the_requested_profile_and_suppression() {
    let mut session = Session::start().await;
    let fold_source = "puts [llength [list a b c]]\n";
    let fold_uri = uri("optimise-profile");
    session.open(&fold_uri, fold_source, "tcl8.6").await;
    let full = execute(
        &mut session,
        "tcl-lsp.optimiseDocument",
        serde_json::json!([fold_uri, "full"]),
    )
    .await;
    assert!(
        full["source"].as_str().unwrap().contains("puts 3"),
        "{full}"
    );
    assert_ne!(full["optimisations"].as_array().unwrap().len(), 0);
    let fallback = execute(
        &mut session,
        "tcl-lsp.optimiseDocument",
        serde_json::json!([fold_uri, "not-a-profile"]),
    )
    .await;
    assert!(!fallback["source"].as_str().unwrap().contains("puts 3"));

    let plain_uri = uri("optimise-noqa-plain");
    let plain = "set x [expr {1 + 2}]\nputs $x\n";
    session.open(&plain_uri, plain, "tcl8.6").await;
    let plain_result = execute(
        &mut session,
        "tcl-lsp.optimiseDocument",
        serde_json::json!([plain_uri, "aggressive"]),
    )
    .await;
    assert!(
        plain_result["optimisations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["code"] == "O100")
    );

    let noqa_uri = uri("optimise-noqa");
    let noqa = "set x [expr {1 + 2}]\n# noqa\nputs $x\n";
    session.open(&noqa_uri, noqa, "tcl8.6").await;
    let noqa_result = execute(
        &mut session,
        "tcl-lsp.optimiseDocument",
        serde_json::json!([noqa_uri, "aggressive"]),
    )
    .await;
    assert!(
        !noqa_result["optimisations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["code"] == "O100")
    );
    session.stop().await;
}

#[tokio::test]
async fn optimise_document_does_not_apply_half_of_a_rewrite_group() {
    let mut session = Session::start().await;
    let source = "proc p {y} {\n    set x [llength $y]\n    # noqa\n    puts $x\n}\n";
    let uri = uri("optimise-group");
    session.open(&uri, source, "tcl8.6").await;
    let result = execute(
        &mut session,
        "tcl-lsp.optimiseDocument",
        serde_json::json!([uri, "aggressive"]),
    )
    .await;
    let optimized = result["source"].as_str().unwrap();
    assert!(optimized.contains("set x [llength $y]") || !optimized.contains("puts $x"));
    assert!(
        !result["optimisations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["code"] == "O127")
    );
    session.stop().await;
}

#[tokio::test]
async fn xc_translate_document_uses_current_open_irules_source() {
    let mut session = Session::start().await;
    let uri = "file:///commands-public-xc-translate.irul";
    let source = "when HTTP_REQUEST {\n    pool my_pool\n}\n";
    session.open_version(uri, source, "f5-irules", 4).await;
    let request = serde_json::json!({"uri": uri, "version": 4, "source": source});
    let document = execute(
        &mut session,
        "tcl-lsp.xcTranslateDocument",
        serde_json::json!([request, "both"]),
    )
    .await;
    assert_eq!(document["source"]["purpose"], "document");
    assert_eq!(document["source"]["uri"], uri);
    assert_eq!(document["source"]["version"], 4);
    assert_eq!(document["source"]["dialect"], "f5-irules");
    let standalone = execute(
        &mut session,
        "tcl-lsp.xcTranslate",
        serde_json::json!([source, "both"]),
    )
    .await;
    assert_eq!(document["items"], standalone["items"]);
    assert_eq!(document["coverage_pct"], standalone["coverage_pct"]);

    let stale = execute(
        &mut session,
        "tcl-lsp.xcTranslateDocument",
        serde_json::json!([{"uri": uri, "version": 3, "source": source}, "both"]),
    )
    .await;
    assert_eq!(stale, serde_json::json!({"unavailable": "stale"}));
    session.stop().await;
}
