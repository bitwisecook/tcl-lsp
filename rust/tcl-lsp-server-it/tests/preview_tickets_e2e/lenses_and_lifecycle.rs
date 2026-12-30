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

#[tokio::test]
async fn proc_lens_resolves_to_show_references_command() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///refs.tcl";
    did_open(&mut writer, uri, "proc helper {} {}\nhelper\nhelper\n").await;
    let request = serde_json::json!({"jsonrpc":"2.0", "id":94, "method":"textDocument/codeLens", "params":{"textDocument":{"uri":uri}}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":94")
        .await
        .expect("code lenses");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let lens = reply["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|lens| lens["range"]["start"]["line"] == 0)
        .expect("proc lens");
    let resolve =
        serde_json::json!({"jsonrpc":"2.0", "id":95, "method":"codeLens/resolve", "params":lens})
            .to_string();
    writer.write_all(frame(&resolve).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":95")
        .await
        .expect("resolved lens");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let command = &reply["result"]["command"];
    assert_eq!(command["command"], "tcl-lsp.showReferences");
    assert!(command["title"].as_str().unwrap().contains("references"));
    assert_eq!(command["arguments"][0], uri);
    assert_eq!(command["arguments"][2].as_array().unwrap().len(), 2);
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn all_rich_document_lenses_resolve_to_a_command() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///rich-lenses.tcl";
    let source = "proc helper {} {}\nhelper\noo::class create Base {\n    variable _options\n    constructor {args} { set _options $args }\n    method get {key} { return [dict get $_options $key] }\n    classmethod make {} { return [Base new] }\n    method unused {} { return 0 }\n}\noo::class create Sub {\n    superclass Base\n}\nset b [Base new]\nputs [$b get foo]\nBase make\nset s [Sub new]\n$s get bar\n";
    did_open(&mut writer, uri, source).await;
    let request = serde_json::json!({"jsonrpc":"2.0", "id":97, "method":"textDocument/codeLens", "params":{"textDocument":{"uri":uri}}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":97")
        .await
        .expect("code lenses");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let lenses = reply["result"].as_array().expect("lenses");
    assert!(lenses.len() >= 4, "{lenses:?}");
    for (index, lens) in lenses.iter().enumerate() {
        let id = 100 + index;
        let request = serde_json::json!({"jsonrpc":"2.0", "id":id, "method":"codeLens/resolve", "params":lens}).to_string();
        writer.write_all(frame(&request).as_bytes()).await.unwrap();
        let reply = read_until_id(&mut reader, &mut writer, &format!("\"id\":{id}"))
            .await
            .expect("resolved lens");
        let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
        let command = &reply["result"]["command"];
        let run = command["command"].as_str().expect("resolved command");
        // A partial count of zero claims nothing, so it has nothing to open.
        let unavailable = command["title"] == "References unavailable";
        assert_eq!(run.is_empty(), unavailable, "{reply}");
    }
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn method_lens_resolves_external_dispatch() {
    crate::install();
    let source = "oo::class create Bar {\n   variable _options\n    constructor {args} {\n         set _options $args\n    }\n\n    method get {key} {\n        return [dict get $_options $key]\n    }\n\n}\nset b [Bar new]\nputs [$b get foo]\n";
    let command = &resolved_member_commands(source, &[6]).await[0];
    assert_eq!(command["command"], "tcl-lsp.showReferences");
    assert_eq!(command["title"], "at least 1 reference");
    assert_eq!(command["arguments"][2].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn same_named_method_and_classmethod_have_distinct_lenses() {
    crate::install();
    // An object runs the later of the two.
    let source = "oo::class create Factory {\n    classmethod make {} { return [Factory new] }\n    method make {} { return 1 }\n}\nset f [Factory new]\n$f make\nFactory make\n";
    let commands = resolved_member_commands(source, &[1, 2]).await;
    // The receiver of `$f make` is read by name, so its count is a minimum.
    assert_eq!(commands[0]["title"], "1 reference", "{commands:?}");
    assert_eq!(commands[1]["title"], "at least 1 reference", "{commands:?}");
    for command in &commands {
        assert_eq!(command["arguments"][2].as_array().unwrap().len(), 1);
    }
    assert_ne!(commands[0]["arguments"][2], commands[1]["arguments"][2]);
}

#[tokio::test]
async fn unused_method_lens_remains_clickable() {
    crate::install();
    let command = &resolved_member_commands(
        "oo::class create Solo {\n    method ping {} { return pong }\n}\n",
        &[1],
    )
    .await[0];
    assert_eq!(command["command"], "tcl-lsp.showReferences");
    assert_eq!(command["title"], "0 references");
    assert_eq!(command["arguments"][2], serde_json::json!([]));
}

#[tokio::test]
async fn same_named_methods_on_distinct_classes_have_distinct_counts() {
    crate::install();
    let source = "oo::class create Bar {\n    method get {} { return 1 }\n}\noo::class create Foo {\n    method get {} { return 2 }\n}\nset b [Bar new]\nputs [$b get]\n";
    let commands = resolved_member_commands(source, &[1, 3]).await;
    assert_eq!(commands[0]["title"], "1 reference");
    assert_eq!(commands[1]["title"], "0 references");
}

#[tokio::test]
async fn inherited_method_lens_counts_subclass_dispatch() {
    crate::install();
    let source = "oo::class create Base {\n    method get {key} { return $key }\n}\noo::class create Sub {\n    superclass Base\n}\nset s [Sub new]\n$s get x\n";
    let command = &resolved_member_commands(source, &[1]).await[0];
    assert_eq!(command["title"], "at least 1 reference");
}

#[tokio::test]
async fn change_to_unopened_document_does_not_publish_symbols() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///missing-document.tcl";
    let change = serde_json::json!({"jsonrpc":"2.0", "method":"textDocument/didChange", "params":{"textDocument":{"uri":uri,"version":5}, "contentChanges":[{"text":"proc phantom {} {}\n"}]}}).to_string();
    writer.write_all(frame(&change).as_bytes()).await.unwrap();
    let request = serde_json::json!({"jsonrpc":"2.0", "id":96, "method":"textDocument/documentSymbol", "params":{"textDocument":{"uri":uri}}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":96")
        .await
        .expect("symbol response");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert!(!reply["result"].to_string().contains("phantom"), "{reply}");
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn closing_a_missing_file_clears_its_published_diagnostics() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///closed-missing-document.tcl";
    let source = "proc foo {} { set unused 1 }\n";
    did_open(&mut writer, uri, source).await;
    // A nonempty push proves the client has a badge to clear. The publisher
    // commits the corresponding pull-cache entry before it sends this push.
    let deadline = tokio::time::Instant::now() + ANALYSIS_BACKSTOP;
    loop {
        let diagnostics = published_codes_before(&mut reader, &mut writer, uri, deadline)
            .await
            .expect("nonempty open diagnostics");
        if diagnostics.contains("W211") {
            break;
        }
    }
    did_close(&mut writer, uri).await;
    let deadline = tokio::time::Instant::now() + ANALYSIS_BACKSTOP;
    loop {
        let publish = published_codes_before(&mut reader, &mut writer, uri, deadline)
            .await
            .expect("empty close diagnostics");
        let publish: serde_json::Value = serde_json::from_str(&publish).unwrap();
        if publish["params"]["diagnostics"]
            .as_array()
            .unwrap()
            .is_empty()
        {
            break;
        }
    }
    let request = serde_json::json!({"jsonrpc":"2.0", "id":98, "method":"workspace/diagnostic", "params":{"previousResultIds":[]}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":98")
        .await
        .expect("workspace diagnostics");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let reports = reply["result"]["items"]
        .as_array()
        .expect("workspace diagnostic reports");
    assert!(reports.iter().all(|report| report["uri"] != uri), "{reply}");
    drop(writer);
    server.abort();
}
