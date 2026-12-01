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

async fn diagnostics(session: &mut Session, uri: &str) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let response = loop {
        let response = tokio::time::timeout_at(
            deadline,
            session.request(
                "textDocument/diagnostic",
                json!({"textDocument": {"uri": uri}}),
            ),
        )
        .await
        .expect("diagnostic request deadline");
        if response.pointer("/error/code").and_then(Value::as_i64) == Some(-32801)
            && matches!(
                response
                    .pointer("/error/data/reason")
                    .and_then(Value::as_str),
                Some("cancelled" | "pending")
            )
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            continue;
        }
        break response;
    };
    assert!(
        response.get("error").is_none(),
        "diagnostic request: {response}"
    );
    response["result"]["items"]
        .as_array()
        .expect("diagnostic items")
        .clone()
}

fn has_code(items: &[Value], code: &str) -> bool {
    items.iter().any(|diagnostic| diagnostic["code"] == code)
}

#[tokio::test]
async fn bigip_validator_diagnostics_are_available_and_configurable_over_lsp() {
    let mut session = Session::start().await;
    let uri = "file:///Common/public-validation.conf";
    let source = "ltm rule /Common/r {\n  when HTTP_REQUEST {\n    pool /Common/missing\n  }\n}\n";
    session.open(uri, source, "tcl-bigip").await;
    let baseline = diagnostics(&mut session, uri).await;
    assert!(
        has_code(&baseline, "BIGIP6002"),
        "unknown pool: {baseline:?}"
    );

    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"tclLsp": {"diagnostics": {"BIGIP6002": false}}}}),
        )
        .await;
    let filtered = diagnostics(&mut session, uri).await;
    assert!(
        !has_code(&filtered, "BIGIP6002"),
        "filtered model code: {filtered:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn apl_presentation_findings_are_returned_by_public_diagnostics() {
    let mut session = Session::start().await;
    let uri = "file:///app/presentation.apl";
    session
        .open(
            "file:///app/implementation",
            "set x $::basic__addr\n",
            "tcl8.6",
        )
        .await;
    session
        .open(
            uri,
            "section basic {\n  string addr\n  string port\n}\n",
            "tcl-apl",
        )
        .await;
    let items = diagnostics(&mut session, uri).await;
    assert!(has_code(&items, "IAPP7002"), "unused APL field: {items:?}");
    session.stop().await;
}

#[tokio::test]
async fn model_validation_composes_with_bidi_diagnostics() {
    let mut session = Session::start().await;
    let uri = "file:///Common/bidi-validation.conf";
    let source = "ltm rule /Common/r {\n  # \u{202e}hidden\n  when HTTP_REQUEST {\n    pool /Common/missing\n  }\n}\n";
    session.open(uri, source, "tcl-bigip").await;
    let items = diagnostics(&mut session, uri).await;
    assert!(
        has_code(&items, "BIGIP6002"),
        "validator finding: {items:?}"
    );
    assert!(has_code(&items, "W305"), "bidi finding: {items:?}");
    session.stop().await;
}

#[tokio::test]
async fn changed_provider_signature_refreshes_open_caller_diagnostics() {
    let mut session = Session::start().await;
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"tclLsp": {"features": {"crossFileResolution": true}}}}),
        )
        .await;
    let provider = "file:///project/provider.tcl";
    let caller = "file:///project/caller.tcl";
    session
        .open(provider, "proc helper {one} {}\n", "tcl8.6")
        .await;
    session.open(caller, "helper 1 2\n", "tcl8.6").await;
    let before = diagnostics(&mut session, caller).await;
    assert!(
        has_code(&before, "E003"),
        "arity diagnostic before edit: {before:?}"
    );

    session
        .change(provider, "proc helper {one two} {}\n", 2)
        .await;
    let after = diagnostics(&mut session, caller).await;
    assert!(
        !has_code(&after, "E003"),
        "caller diagnostics after edit: {after:?}"
    );
    session.stop().await;
}
