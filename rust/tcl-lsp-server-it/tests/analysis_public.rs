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

use std::time::Duration;

use serde_json::{Value, json};
use support::Session;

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

async fn diagnostics(session: &mut Session, uri: &str) -> Vec<Value> {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let response = session
                .request(
                    "textDocument/diagnostic",
                    json!({"textDocument": {"uri": uri}}),
                )
                .await;
            if matches!(
                response
                    .pointer("/error/data/reason")
                    .and_then(Value::as_str),
                Some("pending" | "stale")
            ) {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            return response
                .pointer("/result/items")
                .and_then(Value::as_array)
                .unwrap_or_else(|| panic!("diagnostic report: {response}"))
                .clone();
        }
    })
    .await
    .unwrap_or_else(|_| panic!("diagnostic report did not settle for {uri}"))
}

async fn configure_non_ascii(session: &mut Session, uri: &str, mode: &str, disabled: bool) {
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"tclLsp": {"style": {"nonAscii": mode}, "diagnostics": {"W108": !disabled}}}}),
        )
        .await;
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let effective = execute(session, "tcl-lsp.getEffectiveConfig", json!([uri])).await;
            if effective["non_ascii_mode"] == mode
                && effective["disabled_diagnostics"]
                    .as_array()
                    .is_some_and(|codes| codes.contains(&json!("W108")) == disabled)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!("non-ASCII mode {mode}, W108 disabled={disabled}, did not settle for {uri}")
    });
}

#[tokio::test]
async fn configured_non_ascii_mode_and_disabled_diagnostics_are_visible_at_lsp_boundary() {
    let mut session = Session::start().await;
    let uri = "file:///analysis-public-config.tcl";
    let source = "set x “hi”\n";
    session.open(uri, source, "tcl8.6").await;
    configure_non_ascii(&mut session, uri, "off", false).await;
    let items = diagnostics(&mut session, uri).await;
    assert!(
        !items.iter().any(|item| item["code"] == "W108"),
        "{items:?}"
    );

    configure_non_ascii(&mut session, uri, "strict", false).await;
    let strict = diagnostics(&mut session, uri).await;
    assert!(
        strict.iter().any(|item| item["code"] == "W108"),
        "{strict:?}"
    );

    configure_non_ascii(&mut session, uri, "strict", true).await;
    let items = diagnostics(&mut session, uri).await;
    assert!(
        !items.iter().any(|item| item["code"] == "W108"),
        "{items:?}"
    );
    session.change(uri, "set x “changed”\n", 2).await;
    let changed = diagnostics(&mut session, uri).await;
    assert!(
        !changed.iter().any(|item| item["code"] == "W108"),
        "the live setting survives a document edit: {changed:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn public_dialect_catalogue_and_registry_query_are_available() {
    let mut session = Session::start().await;
    let events = execute(
        &mut session,
        "tcl-lsp.describeIruleEvent",
        json!(["HTTP_REQUEST"]),
    )
    .await;
    assert_eq!(events["known"], true);
    let dialects = execute(&mut session, "tcl-lsp.listDialects", json!([])).await;
    assert!(
        dialects
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "f5-irules")
    );
    session.stop().await;
}

#[tokio::test]
async fn public_workspace_symbols_normalise_lone_carriage_return_lines() {
    let mut session = Session::start().await;
    let uri = "file:///analysis-public-old-mac.tcl";
    session
        .open(uri, "# note\rproc current {} {}\r", "tcl8.6")
        .await;
    let symbols = session
        .request("workspace/symbol", json!({"query": "current"}))
        .await;
    assert!(symbols.get("error").is_none(), "{symbols}");
    let rows = symbols
        .pointer("/result")
        .and_then(Value::as_array)
        .unwrap();
    assert!(rows.iter().any(|row| row["name"] == "current"), "{rows:?}");
    session.stop().await;
}

#[tokio::test]
async fn public_pkg_index_diagnostics_honour_implicit_directory_variable() {
    let mut session = Session::start().await;
    let uri = "file:///analysis-public/packages/demo/pkgIndex.tcl";
    session
        .open(uri, "set dir first\nset dir second\nputs $dir\n", "tcl8.6")
        .await;
    let items = diagnostics(&mut session, uri).await;
    assert!(
        !items.iter().any(|item| item["code"] == "W220"),
        "{items:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn public_workspace_symbols_include_factory_created_class() {
    let mut session = Session::start().await;
    let factory_uri = "file:///analysis-public/factory.tcl";
    let consumer_uri = "file:///analysis-public/consumer.tcl";
    let factory = concat!(
        "oo::class create ::tk::MegawidgetClass {}\n",
        "oo::class create ::tk::Megawidget {\n",
        "    superclass oo::class\n",
        "    self method create {name superclasses body} {\n",
        "        next $name [list superclass ::tk::MegawidgetClass {*}$superclasses]\\;$body\n",
        "    }\n",
        "}\n",
    );
    let consumer = concat!(
        "::tk::Megawidget create IconList FocusableWidget {\n",
        "    method GetSpecs {} { return iconlist }\n",
        "}\n",
    );
    session.open(factory_uri, factory, "tcl9.0").await;
    session.open(consumer_uri, consumer, "tcl9.0").await;
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let symbols = session
                .request("workspace/symbol", json!({"query": "IconList"}))
                .await;
            assert!(symbols.get("error").is_none(), "{symbols}");
            if symbols["result"].as_array().is_some_and(|rows| {
                rows.iter()
                    .any(|row| row["name"] == "IconList" && row["location"]["uri"] == consumer_uri)
            }) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("factory-created IconList class in the consumer document");

    let outline = session
        .request(
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": consumer_uri}}),
        )
        .await;
    assert!(outline.get("error").is_none(), "{outline}");
    let class = outline["result"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["name"] == "IconList"))
        .unwrap_or_else(|| panic!("factory-created class outline: {outline}"));
    assert!(
        class["children"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["name"] == "GetSpecs")),
        "{class}"
    );
    session.stop().await;
}
