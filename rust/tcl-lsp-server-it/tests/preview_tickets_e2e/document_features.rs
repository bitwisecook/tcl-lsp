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

use super::*;

fn pack_provider_child(test: &str) -> bool {
    const CHILD: &str = "TCL_LSP_PACK_PROVIDER_TEST_CHILD";
    let test = format!("document_features::{test}");
    if std::env::var(CHILD).is_ok_and(|child| child == test) {
        return true;
    }
    // The active pack set is process-wide. Give each server its own
    // publication slot, even when the rest of the harness runs concurrently.
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &test, "--test-threads=1", "--nocapture"])
        .env(CHILD, &test)
        .output()
        .expect("run the pack provider test in a separate process");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("test result: ok. 1 passed;"),
        "{test}: {stdout}\n{}",
        String::from_utf8_lossy(&output.stderr),
    );
    false
}

/// TP: a member spelling no consumer names reaches every provider through its
/// row. A workspace pack declares a private definer whose one member,
/// `mymethod`, is a callable on the instances; the class outline lists the
/// method it declares, hover on its declared name describes it, and
/// go-to-definition from a call through an instance lands on it — with no
/// edit to the analyser or the providers.
#[tokio::test]
async fn a_pack_declared_member_spelling_reaches_every_provider() {
    if !pack_provider_child("a_pack_declared_member_spelling_reaches_every_provider") {
        return;
    }
    crate::install();
    let (symbols, hover, definition) =
        member_effect_providers("callable", "{callable -receiver instance -role method}", "").await;
    // `SymbolKind::Method` is 6.
    assert!(
        symbols.contains(&("greet".to_owned(), 6)),
        "the outline lists `greet` as a method: {symbols:?}",
    );
    assert!(
        hover.to_string().contains("greet"),
        "hover on the declared name describes the method: {hover}",
    );
    assert!(
        definition.to_string().contains(r#""line":1"#),
        "`rex greet` resolves to the declaration on line 1: {definition}",
    );
}

/// TN: the same member row with `-effect configuration` declares nothing, so
/// no provider sees a method called `greet`.
#[tokio::test]
async fn a_pack_declared_configuration_member_declares_no_method() {
    if !pack_provider_child("a_pack_declared_configuration_member_declares_no_method") {
        return;
    }
    crate::install();
    let (symbols, _hover, definition) =
        member_effect_providers("configuration", "configuration", "").await;
    assert!(
        !symbols.iter().any(|(name, _)| name == "greet"),
        "a configuration member declares no method: {symbols:?}",
    );
    assert!(
        !definition.to_string().contains(r#""line":1"#),
        "`rex greet` resolves to nothing: {definition}",
    );
}

#[tokio::test]
async fn an_opaque_call_keeps_pack_instance_method_navigation() {
    if !pack_provider_child("an_opaque_call_keeps_pack_instance_method_navigation") {
        return;
    }
    crate::install();
    let (symbols, _, definition) = member_effect_providers(
        "opaque_call",
        "{callable -receiver instance -role method}",
        "opaque_mutation\n",
    )
    .await;
    assert!(symbols.contains(&("greet".to_owned(), 6)), "{symbols:?}");
    // The call may have changed the receiver; navigation goes by its name.
    assert_eq!(definition[0]["range"]["start"]["line"], 1, "{definition}");
}

#[tokio::test]
async fn opening_and_changing_a_document_updates_symbols() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///document-update.tcl";
    did_open(&mut writer, uri, "proc before {} {}\n").await;
    let request = |id: u32| {
        serde_json::json!({"jsonrpc":"2.0", "id":id, "method":"textDocument/documentSymbol", "params":{"textDocument":{"uri":uri}}}).to_string()
    };
    writer
        .write_all(frame(&request(90)).as_bytes())
        .await
        .unwrap();
    let opened = read_until_id(&mut reader, &mut writer, "\"id\":90")
        .await
        .expect("open symbols");
    assert!(opened.contains("before"), "{opened}");
    let change = serde_json::json!({"jsonrpc":"2.0", "method":"textDocument/didChange", "params":{"textDocument":{"uri":uri,"version":2}, "contentChanges":[{"text":"proc after {} {}\n"}]}}).to_string();
    writer.write_all(frame(&change).as_bytes()).await.unwrap();
    writer
        .write_all(frame(&request(91)).as_bytes())
        .await
        .unwrap();
    let updated = read_until_id(&mut reader, &mut writer, "\"id\":91")
        .await
        .expect("updated symbols");
    assert!(updated.contains("after"), "{updated}");
    assert!(!updated.contains("before"), "{updated}");
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn selection_range_answers_every_position() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///selection-range.tcl";
    did_open(&mut writer, uri, "set x 1\n").await;
    let request = serde_json::json!({"jsonrpc":"2.0", "id":92, "method":"textDocument/selectionRange", "params":{"textDocument":{"uri":uri}, "positions":[{"line":0,"character":4},{"line":99,"character":0},{"line":0,"character":0}]}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":92")
        .await
        .expect("selection ranges");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(
        reply["result"]
            .as_array()
            .expect("selection range array")
            .len(),
        3
    );
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn bigip_irule_pool_reference_has_a_document_link() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///bigip.conf";
    let source = "ltm pool /Common/web_pool { }\nltm rule /Common/r {\nwhen HTTP_REQUEST { pool /Common/web_pool }\n}\n";
    let open = serde_json::json!({"jsonrpc":"2.0", "method":"textDocument/didOpen", "params":{"textDocument":{"uri":uri,"languageId":"f5-bigip","version":1,"text":source}}}).to_string();
    writer.write_all(frame(&open).as_bytes()).await.unwrap();
    let request = serde_json::json!({"jsonrpc":"2.0", "id":93, "method":"textDocument/documentLink", "params":{"textDocument":{"uri":uri}}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":93")
        .await
        .expect("document links");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let link = reply["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["tooltip"] == "Go to /Common/web_pool")
        .expect("pool link");
    assert!(link["target"].as_str().unwrap().contains("#L1"), "{link}");
    drop(writer);
    server.abort();
}
