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

const MEMBER_SOURCE: &str =
    "oo::class create C {method ping {} {}; method body {} {my ping; my ping}}";

fn document_uri(name: &str) -> String {
    format!("file:///readonly-reports-{name}.tcl")
}

fn ping_lens(lenses: &serde_json::Value) -> serde_json::Value {
    let declaration_column = MEMBER_SOURCE.find("ping").unwrap();
    lenses
        .as_array()
        .expect("codeLens result is an array")
        .iter()
        .find(|lens| {
            lens.pointer("/range/start/character") == Some(&serde_json::json!(declaration_column))
        })
        .cloned()
        .expect("a code lens on the ping declaration")
}

async fn member_lenses(session: &mut Session, uri: &str) -> serde_json::Value {
    let response = session
        .request(
            "textDocument/codeLens",
            serde_json::json!({"textDocument": {"uri": uri}}),
        )
        .await;
    response
        .get("result")
        .cloned()
        .unwrap_or(serde_json::Value::Null)
}

async fn resolve_lens(session: &mut Session, lens: &serde_json::Value) -> serde_json::Value {
    session.request("codeLens/resolve", lens.clone()).await
}

#[tokio::test]
async fn readonly_member_wire_retains_owner_and_partial_coverage() {
    let mut session = Session::start().await;
    let uri = document_uri("single-member-owner");
    session.open(&uri, MEMBER_SOURCE, "tcl8.6").await;

    let mut lens = ping_lens(&member_lenses(&mut session, &uri).await);
    assert!(lens.pointer("/data/originalDeclaration").is_some());
    assert_eq!(
        lens["data"]["sourceReferenceCoverage"],
        "complete-source-census"
    );
    lens["data"]["sourceReferenceCoverage"] = serde_json::json!("existing-inventory");
    lens["data"]["qname"] = serde_json::json!("::unrelated");
    let resolved = resolve_lens(&mut session, &lens).await;
    assert_eq!(
        resolved.pointer("/result/data/sourceReferenceCoverage"),
        Some(&serde_json::json!("complete-source-census"))
    );
    let command = resolved
        .pointer("/result/command")
        .expect("resolved member lens command");
    assert_eq!(command["command"], "tcl-lsp.showReferences");
    assert_eq!(command["title"], "2 references");
    let locations = command["arguments"][2].as_array().unwrap();
    assert_eq!(locations.len(), 2);
    assert!(locations.iter().all(|location| location["uri"] == uri));

    session
        .open(
            &document_uri("separate-open-owner"),
            "proc other {} {}",
            "tcl8.6",
        )
        .await;
    let lens = ping_lens(&member_lenses(&mut session, &uri).await);
    let resolved = resolve_lens(&mut session, &lens).await;
    assert_eq!(
        resolved.pointer("/result/data/sourceReferenceCoverage"),
        Some(&serde_json::json!("partial"))
    );
    assert_eq!(
        resolved.pointer("/result/command/title"),
        Some(&serde_json::json!("at least 2 references"))
    );
    session.stop().await;
}

#[tokio::test]
async fn readonly_member_wire_withdraws_a_replaced_declaration() {
    let mut session = Session::start().await;
    let uri = document_uri("changed-member-owner");
    session.open(&uri, MEMBER_SOURCE, "tcl8.6").await;
    let stale = ping_lens(&member_lenses(&mut session, &uri).await);

    session
        .change(
            &uri,
            "oo::class create C {method changed {} {}; method body {} {my changed}}",
            2,
        )
        .await;
    let resolved = resolve_lens(&mut session, &stale).await;
    let result = resolved.get("result").expect("resolved stale lens");
    assert!(result.get("command").is_none());
    session.stop().await;
}

#[tokio::test]
async fn readonly_member_census_stays_partial_beside_other_documents() {
    let mut session = Session::start().await;
    let uri = document_uri("partial-member-owner");
    session.open(&uri, MEMBER_SOURCE, "tcl8.6").await;
    session
        .open(
            &document_uri("partial-member-neighbour"),
            "proc unrelated {} {}",
            "tcl8.6",
        )
        .await;

    let lens = ping_lens(&member_lenses(&mut session, &uri).await);
    assert_eq!(lens["data"]["sourceReferenceCoverage"], "partial");
    let resolved = resolve_lens(&mut session, &lens).await;
    assert_eq!(
        resolved.pointer("/result/data/sourceReferenceCoverage"),
        Some(&serde_json::json!("partial"))
    );
    assert_eq!(
        resolved.pointer("/result/command/title"),
        Some(&serde_json::json!("at least 2 references"))
    );
    session.stop().await;
}

#[tokio::test]
async fn member_references_follow_the_current_open_document() {
    let mut session = Session::start().await;
    let uri = document_uri("references-current");
    session.open(&uri, MEMBER_SOURCE, "tcl8.6").await;
    let response = session
        .request(
            "textDocument/references",
            serde_json::json!({
                "textDocument": {"uri": uri},
                "position": {"line": 0, "character": MEMBER_SOURCE.find("ping").unwrap()},
                "context": {"includeDeclaration": false}
            }),
        )
        .await;
    assert!(response.get("error").is_none(), "references: {response}");
    assert!(
        response
            .pointer("/result")
            .and_then(serde_json::Value::as_array)
            .is_some()
    );
    session.stop().await;
}

#[tokio::test]
async fn workspace_symbol_rows_follow_open_document_edits() {
    let mut session = Session::start().await;
    let uri = document_uri("workspace-symbol");
    session.open(&uri, "proc before {} {}", "tcl8.6").await;
    let query = |query: &str| serde_json::json!({"query": query});
    let before = session.request("workspace/symbol", query("before")).await;
    assert!(
        before
            .pointer("/result")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|rows| rows.iter().any(|row| row["name"] == "before"))
    );

    session.change(&uri, "proc after {} {}", 2).await;
    let after = session.request("workspace/symbol", query("after")).await;
    assert!(
        after
            .pointer("/result")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|rows| rows.iter().any(|row| row["name"] == "after"))
    );
    let removed = session.request("workspace/symbol", query("before")).await;
    assert!(
        removed
            .pointer("/result")
            .and_then(serde_json::Value::as_array)
            .is_none_or(Vec::is_empty)
    );
    session.stop().await;
}

#[tokio::test]
async fn issued_call_hierarchy_handles_round_trip_through_public_requests() {
    let mut session = Session::start().await;
    let caller = document_uri("call-caller");
    let target = document_uri("call-target");
    session
        .open(&caller, "proc caller {} {helper}\n", "tcl8.6")
        .await;
    session.open(&target, "proc helper {} {}\n", "tcl8.6").await;
    let prepared = session
        .request(
            "textDocument/prepareCallHierarchy",
            serde_json::json!({
                "textDocument": {"uri": caller},
                "position": {"line": 0, "character": 18}
            }),
        )
        .await;
    let mut item = prepared
        .pointer("/result/0")
        .expect("prepared call hierarchy item")
        .clone();
    assert!(item.pointer("/data/originalDeclaration").is_some());
    assert_eq!(item["uri"], target);
    item["name"] = serde_json::json!("client label has no identity");
    item["detail"] = serde_json::json!("untrusted");
    let origin = serde_json::json!({"line": 0, "character": 0});
    item["range"] = serde_json::json!({"start": origin, "end": origin});
    item["selectionRange"] = item["range"].clone();
    let incoming = session
        .request(
            "callHierarchy/incomingCalls",
            serde_json::json!({"item": item}),
        )
        .await;
    assert!(
        incoming.pointer("/result/0").is_some(),
        "incoming: {incoming}"
    );
    assert_eq!(incoming["result"][0]["from"]["uri"], caller);
    assert_eq!(incoming["result"][0]["from"]["name"], "caller");
    let outgoing = session
        .request(
            "callHierarchy/outgoingCalls",
            serde_json::json!({"item": incoming["result"][0]["from"]}),
        )
        .await;
    assert_eq!(
        outgoing.pointer("/result/0/to/uri"),
        Some(&serde_json::json!(target))
    );
    assert!(
        outgoing
            .pointer("/result/0/to/data/originalDeclaration")
            .is_some()
    );
    session.stop().await;
}

#[tokio::test]
async fn source_child_definition_uses_the_open_child_document() {
    let mut session = Session::start().await;
    let main = "file:///readonly-source/main.tcl";
    let child = "file:///readonly-source/child.tcl";
    session
        .open(child, "proc helper {value} {return $value}\n", "tcl8.6")
        .await;
    let main_text = "source child.tcl\nproc caller {} {return [helper 7]}\n";
    session.open(main, main_text, "tcl8.6").await;
    let offset = main_text.find("helper").unwrap();
    let response = session
        .request(
            "textDocument/definition",
            serde_json::json!({
                "textDocument": {"uri": main},
                "position": {"line": 1, "character": offset - main_text.find('\n').unwrap() - 1}
            }),
        )
        .await;
    let result = response.get("result").expect("definition response");
    assert!(
        result.is_array() || result.is_object(),
        "definition: {response}"
    );
    let locations = result
        .as_array()
        .cloned()
        .unwrap_or_else(|| vec![result.clone()]);
    assert!(
        locations.iter().any(|location| location["uri"] == child),
        "definition: {response}"
    );
    session.stop().await;
}

#[tokio::test]
async fn coarse_semantic_tokens_are_returned_for_current_source() {
    let mut session = Session::start().await;
    let uri = document_uri("semantic-source");
    session
        .open(&uri, "proc sample {value} {return $value}\n", "tcl8.6")
        .await;
    let response = session
        .request(
            "textDocument/semanticTokens/full",
            serde_json::json!({"textDocument": {"uri": uri}}),
        )
        .await;
    let tokens = response
        .pointer("/result/data")
        .and_then(serde_json::Value::as_array)
        .expect("semantic token data");
    assert!(!tokens.is_empty());
    session.stop().await;
}

#[tokio::test]
async fn actual_code_action_endpoint_preserves_the_open_document_version() {
    let mut session = Session::start().await;
    let uri = document_uri("code-action-version");
    session
        .open_version(&uri, "proc p {} {unset xs}\np\n", "tcl8.6", 23)
        .await;
    let response = session
        .request(
            "textDocument/codeAction",
            serde_json::json!({
                "textDocument": {"uri": uri},
                "range": {"start": {"line": 0, "character": 11}, "end": {"line": 0, "character": 19}},
                "context": {"diagnostics": []}
            }),
        )
        .await;
    let actions = response
        .pointer("/result")
        .and_then(serde_json::Value::as_array)
        .expect("code action list");
    let action = actions
        .iter()
        .find(|action| action["title"] == "Add '-nocomplain' to unset")
        .expect("unset code action");
    assert!(action.pointer("/edit/changes").is_none());
    let document = action
        .pointer("/edit/documentChanges/0")
        .expect("versioned document edit");
    assert_eq!(
        document.pointer("/textDocument/uri"),
        Some(&serde_json::json!(uri))
    );
    assert_eq!(
        document.pointer("/textDocument/version"),
        Some(&serde_json::json!(23))
    );
    assert!(!document["edits"].as_array().unwrap().is_empty());
    session.stop().await;
}
