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

use serde_json::{Value, json};
use support::Session;

const STYLE_SOURCE: &str = "set value 1  \n";
const EXPR_SOURCE: &str = "set y [expr $a + $b]\n";

async fn diagnostics(session: &mut Session, uri: &str) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let response = session
            .request(
                "textDocument/diagnostic",
                json!({"textDocument": {"uri": uri}}),
            )
            .await;
        if response.get("error").is_some_and(|error| {
            error.pointer("/data/reason").and_then(Value::as_str) == Some("pending")
        }) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "diagnostics remained pending"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            continue;
        }
        assert!(
            response.get("error").is_none(),
            "diagnostic request: {response}"
        );
        return response["result"]["items"]
            .as_array()
            .expect("diagnostic items")
            .clone();
    }
}

async fn diagnostics_until(
    session: &mut Session,
    uri: &str,
    description: &str,
    predicate: impl Fn(&[Value]) -> bool,
) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let items = tokio::time::timeout_at(deadline, diagnostics(session, uri))
            .await
            .unwrap_or_else(|_| panic!("diagnostics did not reach {description}"));
        if predicate(&items) {
            return items;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "diagnostics did not reach {description}: {items:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

async fn execute(session: &mut Session, command: &str, arguments: Value) -> Value {
    let response = session
        .request(
            "workspace/executeCommand",
            json!({"command": command, "arguments": arguments}),
        )
        .await;
    assert!(response.get("error").is_none(), "{command}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

fn has_code(items: &[Value], code: &str) -> bool {
    items.iter().any(|item| item["code"] == code)
}

async fn configure(session: &mut Session, settings: Value) {
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": settings}),
        )
        .await;
}

#[tokio::test]
async fn diagnostics_master_switch_clears_and_restores_public_report() {
    let mut session = Session::start().await;
    let uri = "file:///pipeline-master.tcl";
    session.open(uri, STYLE_SOURCE, "tcl8.6").await;
    assert!(has_code(&diagnostics(&mut session, uri).await, "W112"));

    configure(
        &mut session,
        json!({"tclLsp": {"features": {"diagnostics": false}}}),
    )
    .await;
    let disabled = diagnostics_until(&mut session, uri, "an empty disabled report", |items| {
        items.is_empty()
    })
    .await;
    assert!(disabled.is_empty(), "disabled diagnostics: {disabled:?}");

    configure(
        &mut session,
        json!({"tclLsp": {"features": {"diagnostics": true}}}),
    )
    .await;
    let restored = diagnostics_until(&mut session, uri, "the restored W112 warning", |items| {
        has_code(items, "W112")
    })
    .await;
    assert!(
        has_code(&restored, "W112"),
        "restored diagnostics: {restored:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn global_exclude_glob_filters_only_matching_documents_and_can_be_cleared() {
    let mut session = Session::start().await;
    let excluded = "file:///pipeline/api.ruff";
    let sibling = "file:///pipeline/api.tcl";
    session.open(excluded, STYLE_SOURCE, "tcl8.6").await;
    session.open(sibling, STYLE_SOURCE, "tcl8.6").await;
    assert!(has_code(&diagnostics(&mut session, excluded).await, "W112"));
    assert!(has_code(&diagnostics(&mut session, sibling).await, "W112"));
    configure(
        &mut session,
        json!({"tclLsp": {"diagnostics": {"exclude": ["*.ruff"]}}}),
    )
    .await;
    assert_eq!(
        diagnostics_until(
            &mut session,
            excluded,
            "the excluded document to clear",
            |items| { items.is_empty() }
        )
        .await,
        [] as [serde_json::Value; 0]
    );
    assert!(has_code(
        &diagnostics_until(&mut session, sibling, "the sibling W112 warning", |items| {
            has_code(items, "W112")
        })
        .await,
        "W112"
    ));

    configure(
        &mut session,
        json!({"tclLsp": {"diagnostics": {"exclude": []}}}),
    )
    .await;
    assert!(has_code(
        &diagnostics_until(
            &mut session,
            excluded,
            "the restored excluded-file W112 warning",
            |items| { has_code(items, "W112") }
        )
        .await,
        "W112"
    ));
    session.stop().await;
}

#[tokio::test]
async fn optimiser_changes_apply_to_an_already_open_document() {
    let mut session = Session::start().await;
    let uri = "file:///pipeline-optimiser.tcl";
    session.open(uri, EXPR_SOURCE, "tcl8.6").await;
    let before = diagnostics(&mut session, uri).await;
    assert!(
        has_code(&before, "W100") && has_code(&before, "O111"),
        "{before:?}"
    );

    configure(
        &mut session,
        json!({"tclLsp": {"optimiser": {"enabled": false}}}),
    )
    .await;
    let after = diagnostics(&mut session, uri).await;
    assert!(
        has_code(&after, "W100"),
        "ordinary warning stays enabled: {after:?}"
    );
    assert!(
        !has_code(&after, "O111"),
        "optimiser code is withdrawn: {after:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn document_close_and_reopen_recompute_diagnostics_from_current_settings() {
    let mut session = Session::start().await;
    let uri = "file:///pipeline-reopen.tcl";
    session.open(uri, STYLE_SOURCE, "tcl8.6").await;
    assert!(has_code(&diagnostics(&mut session, uri).await, "W112"));
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri}}),
        )
        .await;
    configure(
        &mut session,
        json!({"tclLsp": {"features": {"diagnostics": false}}}),
    )
    .await;
    // The server asks the client for the settings on its own time.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    while execute(&mut session, "tcl-lsp.getEffectiveConfig", json!([uri])).await["features"]["diagnostics"]
        != false
    {
        assert!(tokio::time::Instant::now() < deadline, "settings not read");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    session.open_version(uri, STYLE_SOURCE, "tcl8.6", 2).await;
    let reopened = diagnostics(&mut session, uri).await;
    assert!(
        reopened.is_empty(),
        "reopen observes disabled setting: {reopened:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn concurrent_document_opens_do_not_block_configuration_requests() {
    let mut session = Session::start().await;
    for index in 0..8 {
        let uri = format!("file:///pipeline-batch/document-{index}.tcl");
        session
            .notify(
                "textDocument/didOpen",
                json!({"textDocument": {
                    "uri": uri,
                    "languageId": "tcl8.6",
                    "version": 1,
                    "text": "proc helper {value} {return $value}\nhelper 1\n"
                }}),
            )
            .await;
    }
    let config = execute(
        &mut session,
        "tcl-lsp.getEffectiveConfig",
        json!(["file:///pipeline-batch/document-0.tcl"]),
    )
    .await;
    assert!(
        config.is_object(),
        "configuration responds while documents open: {config}"
    );
    session.stop().await;
}
