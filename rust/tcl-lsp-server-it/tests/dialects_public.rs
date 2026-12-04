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

async fn effective_dialect(session: &mut Session, uri: &str) -> String {
    let value = execute(
        session,
        "tcl-lsp.getEffectiveConfig",
        serde_json::json!([uri]),
    )
    .await;
    value["dialect"]
        .as_str()
        .expect("resolved dialect")
        .to_owned()
}

#[tokio::test]
async fn public_content_signatures_route_spec_tcl_documents() {
    let mut session = Session::start().await;
    let extension_uri = "file:///dialects-public-pack.tclspec";
    session
        .open(extension_uri, "command foo { arity 1 }\n", "tcl")
        .await;
    assert_eq!(
        effective_dialect(&mut session, extension_uri).await,
        "spectcl"
    );

    let signature_uri = "file:///dialects-public-misnamed-pack.tcl";
    session
        .open(signature_uri, "speclib demo 1.0 {\n}\n", "tcl")
        .await;
    assert_eq!(
        effective_dialect(&mut session, signature_uri).await,
        "spectcl"
    );
    session.stop().await;
}

#[tokio::test]
async fn public_content_signatures_route_sslictcl_documents() {
    let mut session = Session::start().await;
    let extension_uri = "file:///dialects-public-site.sslictcl";
    session
        .open(
            extension_uri,
            "sslictcl 1\nendpoint /Common/www {\n}\n",
            "tcl",
        )
        .await;
    assert_eq!(
        effective_dialect(&mut session, extension_uri).await,
        "sslictcl"
    );

    let signature_uri = "file:///dialects-public-misnamed-site.tcl";
    session.open(signature_uri, "sslictcl 1\n", "tcl").await;
    assert_eq!(
        effective_dialect(&mut session, signature_uri).await,
        "sslictcl"
    );
    session.stop().await;
}

#[tokio::test]
async fn public_bigip_language_id_resolves_to_available_profile() {
    let mut session = Session::start().await;
    let uri = "file:///dialects-public-device-config.txt";
    session.open(uri, "ltm virtual v { }\n", "tcl-bigip").await;
    assert_eq!(effective_dialect(&mut session, uri).await, "f5-bigip");

    let dialects = execute(&mut session, "tcl-lsp.listDialects", serde_json::json!([])).await;
    assert!(
        dialects
            .as_array()
            .unwrap()
            .iter()
            .any(|dialect| { dialect["name"] == "f5-bigip" && dialect["kind"] == "language" })
    );
    session.stop().await;
}

#[tokio::test]
async fn public_session_dialect_change_reresolves_open_documents() {
    let mut session = Session::start().await;
    let plain_uri = "file:///dialects-public-plain.tcl";
    let irule_uri = "file:///dialects-public-explicit.irule";
    session.open(plain_uri, "set x 1\n", "plaintext").await;
    session
        .open(irule_uri, "when HTTP_REQUEST { }\n", "tcl-irule")
        .await;
    assert_eq!(effective_dialect(&mut session, plain_uri).await, "tcl8.6");
    assert_eq!(
        effective_dialect(&mut session, irule_uri).await,
        "f5-irules"
    );

    let changed = execute(
        &mut session,
        "tcl-lsp.setDialect",
        serde_json::json!(["tcl9.0"]),
    )
    .await;
    assert_eq!(changed["success"], true);
    assert_eq!(effective_dialect(&mut session, plain_uri).await, "tcl9.0");
    assert_eq!(
        effective_dialect(&mut session, irule_uri).await,
        "f5-irules"
    );
    session.stop().await;
}

#[tokio::test]
async fn public_hint_dialect_survives_following_document_edit() {
    let mut session = Session::start().await;
    let uri = "file:///dialects-public-hinted.tcl";
    session.open(uri, "set x 1\n", "tcl").await;
    session
        .change(uri, "# tcl-dialect: tcl9.0\nset x 1\n", 2)
        .await;
    session
        .change(uri, "# tcl-dialect: tcl9.0\nset x 1\nset y 2\n", 3)
        .await;
    assert_eq!(effective_dialect(&mut session, uri).await, "tcl9.0");
    session.stop().await;
}

#[tokio::test]
async fn public_default_dialect_change_keeps_latest_document_revision_live() {
    let mut session = Session::start().await;
    let uri = "file:///dialects-public-revision.tcl";
    session.open(uri, "set x 1\n", "plaintext").await;
    session.change(uri, "set x 2\n", 2).await;
    let changed = execute(
        &mut session,
        "tcl-lsp.setDialect",
        serde_json::json!(["tcl9.0"]),
    )
    .await;
    assert_eq!(changed["success"], true);
    assert_eq!(effective_dialect(&mut session, uri).await, "tcl9.0");
    session.stop().await;
}

#[tokio::test]
async fn public_reanalysis_after_dialect_change_keeps_document_symbols() {
    let mut session = Session::start().await;
    let uri = "file:///dialects-public-analysis.tcl";
    session.open(uri, "proc helper {} {}\n", "tcl").await;
    let changed = execute(
        &mut session,
        "tcl-lsp.setDialect",
        serde_json::json!(["tcl9.0"]),
    )
    .await;
    assert_eq!(changed["success"], true);
    assert_eq!(effective_dialect(&mut session, uri).await, "tcl9.0");
    let symbols = session
        .request(
            "textDocument/documentSymbol",
            serde_json::json!({"textDocument": {"uri": uri}}),
        )
        .await;
    let result = symbols.get("result").expect("document symbols response");
    assert!(
        result
            .as_array()
            .unwrap()
            .iter()
            .any(|symbol| symbol["name"] == "helper")
    );
    session.stop().await;
}

#[tokio::test]
async fn public_workspace_symbol_query_sees_document_after_dialect_change() {
    let mut session = Session::start().await;
    let uri = "file:///dialects-public-index.tcl";
    session.open(uri, "proc current {} {}\n", "tcl").await;
    let changed = execute(
        &mut session,
        "tcl-lsp.setDialect",
        serde_json::json!(["tcl9.0"]),
    )
    .await;
    assert_eq!(changed["success"], true);
    let symbols = session
        .request("workspace/symbol", serde_json::json!({"query": "current"}))
        .await;
    let result = symbols.get("result").expect("workspace symbols response");
    assert!(
        result
            .as_array()
            .unwrap()
            .iter()
            .any(|symbol| symbol["name"] == "current")
    );
    session.stop().await;
}

#[tokio::test]
async fn public_namespace_source_symbol_remains_queryable_after_dialect_change() {
    let mut session = Session::start().await;
    let helper_uri = "file:///dialects-public-source/b.tcl";
    let caller_uri = "file:///dialects-public-source/a.tcl";
    session.open(helper_uri, "proc helper {} {}\n", "tcl").await;
    session
        .open(caller_uri, "namespace eval ::ns { source b.tcl }\n", "tcl")
        .await;
    let changed = execute(
        &mut session,
        "tcl-lsp.setDocumentDialectOverride",
        serde_json::json!([helper_uri, "tcl9.0"]),
    )
    .await;
    assert_eq!(changed["success"], true);
    assert_eq!(effective_dialect(&mut session, helper_uri).await, "tcl9.0");
    let symbols = session
        .request("workspace/symbol", serde_json::json!({"query": "helper"}))
        .await;
    let result = symbols.get("result").expect("workspace symbols response");
    assert!(result.as_array().unwrap().iter().any(|symbol| {
        symbol["name"]
            .as_str()
            .is_some_and(|name| name.ends_with("helper"))
    }));
    session.stop().await;
}
