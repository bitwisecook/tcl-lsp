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

async fn open(session: &mut Session, docs: &[(&str, &str)]) {
    for (uri, source) in docs {
        session.open(uri, source, "tcl9.0").await;
    }
}

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

async fn rename(session: &mut Session, uri: &str, line: u32, character: u32, name: &str) -> Value {
    request(
        session,
        "textDocument/rename",
        json!({
            "textDocument": {"uri": uri},
            "position": {"line": line, "character": character},
            "newName": name
        }),
    )
    .await
}

async fn wait_for_rename_edits(
    session: &mut Session,
    uri: &str,
    line: u32,
    character: u32,
    name: &str,
) -> Value {
    // Open-document diagnostics can arrive while the workspace index is
    // still changing. Rename can return null while it settles.
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let response = rename(session, uri, line, character, name).await;
            if !response.is_null() {
                return response;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("rename did not publish edits for {uri} at {line}:{character}"))
}

async fn rename_error(
    session: &mut Session,
    uri: &str,
    line: u32,
    character: u32,
    name: &str,
) -> Value {
    let response = session
        .request(
            "textDocument/rename",
            json!({
                "textDocument": {"uri": uri},
                "position": {"line": line, "character": character},
                "newName": name
            }),
        )
        .await;
    response
        .get("error")
        .unwrap_or_else(|| panic!("rename must refuse: {response}"))
        .clone()
}

fn edits(edit: &Value, uri: &str) -> Vec<Value> {
    edit.get("changes")
        .and_then(|changes| changes.get(uri))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

async fn will_rename(session: &mut Session, old_uri: &str, new_uri: &str) -> Value {
    request(
        session,
        "workspace/willRenameFiles",
        json!({"files": [{"oldUri": old_uri, "newUri": new_uri}]}),
    )
    .await
}

fn file_edits(result: &Value) -> Vec<Value> {
    result
        .pointer("/documentChanges/0/edits")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

#[tokio::test]
async fn rename_command_edits_span_documents_and_consumer_origin() {
    let mut session = Session::start().await;
    let lib = "file:///rename-public/lib.tcl";
    let consumer = "file:///rename-public/consumer.tcl";
    open(
        &mut session,
        &[
            (lib, "proc helper {} {}\nhelper\n"),
            (consumer, "helper\nhelper\n"),
        ],
    )
    .await;
    let from_declaration = rename(&mut session, lib, 0, 5, "do_it").await;
    assert_eq!(edits(&from_declaration, lib).len(), 2, "{from_declaration}");
    assert_eq!(
        edits(&from_declaration, consumer).len(),
        2,
        "{from_declaration}"
    );

    let from_consumer = rename(&mut session, consumer, 0, 2, "run_it").await;
    assert_eq!(edits(&from_consumer, lib).len(), 2, "{from_consumer}");
    assert_eq!(edits(&from_consumer, consumer).len(), 2, "{from_consumer}");

    session.change(consumer, "helper\n", 2).await;
    let after_edit = rename(&mut session, lib, 0, 5, "next").await;
    assert_eq!(edits(&after_edit, consumer).len(), 1, "{after_edit}");
    session.stop().await;
}

#[tokio::test]
async fn rename_refuses_workspace_and_builtin_collisions() {
    let mut session = Session::start().await;
    let lib = "file:///rename-public/collisions-lib.tcl";
    let consumer = "file:///rename-public/collisions-consumer.tcl";
    session
        .open(lib, "proc p\\uD800 {} {}\np\\uD800\n", "tcl8.6")
        .await;
    session.open(consumer, "proc do_it {} {}\n", "tcl8.6").await;
    for occupied in ["do_it", "if"] {
        let collision = rename_error(&mut session, lib, 0, 7, occupied).await;
        assert_eq!(collision["data"]["code"], "original-command-collision");
    }
    session.stop().await;
}

#[tokio::test]
async fn rename_tracks_nested_and_shadowed_procedure_owners() {
    let mut session = Session::start().await;
    let lib = "file:///rename-public/duplicate-lib.tcl";
    let consumer = "file:///rename-public/duplicate-consumer.tcl";
    open(
        &mut session,
        &[
            (
                lib,
                "proc List2array {lst} { return ONE }\nproc List2array {lst} { return TWO }\n",
            ),
            (consumer, "List2array x\n"),
        ],
    )
    .await;
    let shadowed = rename(&mut session, lib, 0, 6, "ListToArray").await;
    assert!(
        edits(&shadowed, consumer)
            .iter()
            .any(|e| e["newText"] == "ListToArray"),
        "{shadowed}"
    );
    session.stop().await;

    let mut session = Session::start().await;
    let lib = "file:///rename-public/nested-lib.tcl";
    let consumer = "file:///rename-public/nested-consumer.tcl";
    let source = "namespace eval ticklecharts {}\nproc ticklecharts::activate {bool} {\n if {$bool} {\n proc activate {bool} {puts \"already activated\"}\n }\n}\n";
    open(
        &mut session,
        &[
            (lib, source),
            (
                consumer,
                "ticklecharts::activate 1\nticklecharts::activate 1\n",
            ),
        ],
    )
    .await;
    for (line, character) in [(1, 20), (3, 7)] {
        let changed = rename(&mut session, lib, line, character, "enable").await;
        let consumer_edits = edits(&changed, consumer);
        assert_eq!(consumer_edits.len(), 2, "{changed}");
        // Only the last part of each name is edited.
        for edit in consumer_edits {
            assert_eq!(edit["newText"], "enable", "{changed}");
            assert_eq!(edit["range"]["start"]["character"], 14, "{changed}");
        }
        assert_eq!(edits(&changed, lib).len(), 2, "{changed}");
    }
    session.stop().await;
}

#[tokio::test]
async fn namespace_variable_rename_leaves_same_tail_in_another_namespace_alone() {
    let mut session = Session::start().await;
    let uri = "file:///rename-public/namespace-variable.tcl";
    let source = "namespace eval ::N {set value 1}\n";
    session.open(uri, source, "tcl").await;
    let peer = "file:///rename-public/other-namespace-variable.tcl";
    session
        .open(peer, "namespace eval ::Else {set value 2}\n", "tcl")
        .await;
    let column = u32::try_from(source.find("value").unwrap()).unwrap();
    let changed = wait_for_rename_edits(&mut session, uri, 0, column, "changed").await;
    let rows = edits(&changed, uri);
    assert_eq!(rows.len(), 1, "{changed}");
    assert_eq!(rows[0]["newText"], "changed");
    assert!(edits(&changed, peer).is_empty(), "{changed}");
    session.stop().await;
}

#[tokio::test]
async fn variable_rename_updates_documents_and_refuses_collision() {
    let mut session = Session::start().await;
    let first = "file:///rename-public/variable-a.tcl";
    let second = "file:///rename-public/variable-b.tcl";
    let source = r"set ::N::v\uD800(k) 1; set ::N::v\uD801 2; info exists ::N::v\uD800(k)";
    session.open(first, source, "tcl8.6").await;
    session.open(second, source, "tcl8.6").await;
    let changed = wait_for_rename_edits(&mut session, first, 0, 10, "updated").await;
    for uri in [first, second] {
        let mut rows = edits(&changed, uri);
        rows.sort_by_key(|row| row["range"]["start"]["character"].as_u64());
        assert_eq!(rows.len(), 2, "{changed}");
        for (row, start) in rows.iter().zip([4, 55]) {
            assert_eq!(row["range"]["start"]["character"], start);
            assert_eq!(row["newText"], "::N::updated(k)");
        }
    }
    let collision = "file:///rename-public/variable-collision.tcl";
    session
        .open(collision, "set ::N::updated 1", "tcl8.6")
        .await;
    let refused = rename_error(&mut session, first, 0, 10, "updated").await;
    assert_eq!(
        refused["message"],
        "the replacement names another variable in this workspace"
    );
    session.stop().await;
}

#[tokio::test]
async fn namespace_rename_updates_uses_and_refuses_existing_namespace() {
    let mut session = Session::start().await;
    let first = "file:///rename-public/namespace-a.tcl";
    let second = "file:///rename-public/namespace-b.tcl";
    open(
        &mut session,
        &[
            (first, "namespace eval ::old {proc run {} {}}\n::old::run\n"),
            (second, "namespace eval ::old {set value 1}\n"),
        ],
    )
    .await;
    let changed = rename(&mut session, first, 0, 18, "new").await;
    assert!(!edits(&changed, first).is_empty(), "{changed}");
    assert!(!edits(&changed, second).is_empty(), "{changed}");
    session.stop().await;

    let mut session = Session::start().await;
    let first = "file:///rename-public/namespace-collision-a.tcl";
    let second = "file:///rename-public/namespace-collision-b.tcl";
    open(
        &mut session,
        &[
            (first, "namespace eval ::old {}\n"),
            (second, "namespace eval ::new::child {}\n"),
        ],
    )
    .await;
    let refused = rename_error(&mut session, first, 0, 18, "new").await;
    assert!(
        refused["message"]
            .as_str()
            .unwrap()
            .contains("the target namespace already exists"),
        "{refused}"
    );
    session.stop().await;
}

#[tokio::test]
async fn rename_of_mathfunc_reaches_an_expression_in_another_file() {
    let mut session = Session::start().await;
    let provider = "file:///rename-public/mathfunc-provider.tcl";
    let consumer = "file:///rename-public/mathfunc-consumer.tcl";
    open(
        &mut session,
        &[
            (provider, "proc ::tcl::mathfunc::local {argument} {return $argument}\n::tcl::mathfunc::local 2\n"),
            (consumer, "expr {local(1)}\n"),
        ],
    )
    .await;
    let edit = rename(&mut session, provider, 0, 22, "changed").await;
    let starts = |uri: &str| -> Vec<(u64, u64)> {
        let mut starts: Vec<_> = edit["changes"][uri]
            .as_array()
            .unwrap_or_else(|| panic!("{uri}: {edit}"))
            .iter()
            .map(|change| {
                assert_eq!(change["newText"], "changed");
                let start = &change["range"]["start"];
                (
                    start["line"].as_u64().unwrap(),
                    start["character"].as_u64().unwrap(),
                )
            })
            .collect();
        starts.sort_unstable();
        starts
    };
    assert_eq!(starts(provider), [(0, 22), (1, 17)]);
    assert_eq!(starts(consumer), [(0, 6)]);
    session.stop().await;
}

#[tokio::test]
async fn rename_of_mathfunc_with_a_computed_expression_is_refused() {
    let mut session = Session::start().await;
    let provider = "file:///rename-public/mathfunc-provider.tcl";
    let consumer = "file:///rename-public/mathfunc-consumer.tcl";
    open(
        &mut session,
        &[
            (
                provider,
                "proc ::tcl::mathfunc::local {argument} {return $argument}\n",
            ),
            (consumer, "set e {local(1)}\nexpr $e\n"),
        ],
    )
    .await;
    let refused = rename_error(&mut session, provider, 0, 22, "changed").await;
    assert!(
        refused.to_string().contains("also writes `local`"),
        "{refused}"
    );
    session.stop().await;
}

#[tokio::test]
async fn member_rename_updates_owner_and_collision_is_refused() {
    let mut session = Session::start().await;
    let owner = "file:///rename-public/member-owner.tcl";
    let consumer = "file:///rename-public/member-consumer.tcl";
    open(
        &mut session,
        &[
            (
                owner,
                "oo::class create C {method ping {} {}; method body {} {my ping}}\n",
            ),
            (consumer, "set c [C new]\n$c ping\n"),
        ],
    )
    .await;
    let changed = rename(&mut session, owner, 0, 29, "pong").await;
    assert!(
        edits(&changed, owner)
            .iter()
            .any(|e| e["newText"] == "pong"),
        "{changed}"
    );
    assert!(
        edits(&changed, consumer)
            .iter()
            .any(|e| e["newText"] == "pong"),
        "{changed}"
    );
    let collision = rename_error(&mut session, owner, 0, 29, "destroy").await;
    assert_eq!(collision["data"]["code"], "original-member-collision");
    session.stop().await;
}

#[tokio::test]
async fn will_rename_files_updates_dependent_source_and_skips_unreferenced_files() {
    let mut session = Session::start().await;
    let main = "file:///rename-public/project/main.tcl";
    session
        .open(main, "source lib/old.tcl\nputs hi\n", "tcl9.0")
        .await;
    let result = will_rename(
        &mut session,
        "file:///rename-public/project/lib/old.tcl",
        "file:///rename-public/project/lib/new.tcl",
    )
    .await;
    let rows = file_edits(&result);
    assert_eq!(rows.len(), 1, "{result}");
    assert_eq!(rows[0]["newText"], "lib/new.tcl");
    assert_eq!(rows[0]["range"]["start"]["line"], 0);
    session.stop().await;

    let mut session = Session::start().await;
    session
        .open(
            "file:///rename-public/project/unrelated.tcl",
            "source other.tcl\n",
            "tcl9.0",
        )
        .await;
    let result = will_rename(
        &mut session,
        "file:///rename-public/project/lib/old.tcl",
        "file:///rename-public/project/lib/new.tcl",
    )
    .await;
    assert!(result.is_null(), "{result}");
    session.stop().await;
}

#[tokio::test]
async fn will_rename_preserves_document_version_and_tcl_literal_value() {
    let mut session = Session::start().await;
    let uri = "file:///rename-public/versioned/main.tcl";
    session
        .open_version(uri, "source \"lib/old.tcl\"\n", "tcl9.0", 17)
        .await;
    let result = will_rename(
        &mut session,
        "file:///rename-public/versioned/lib/old.tcl",
        "file:///rename-public/versioned/lib/new%20%24v%5Bunknown%5D%3B.tcl",
    )
    .await;
    let rows = file_edits(&result);
    assert_eq!(rows.len(), 1, "{result}");
    assert_eq!(result["documentChanges"][0]["textDocument"]["version"], 17);
    assert!(
        rows[0]["newText"]
            .as_str()
            .unwrap()
            .contains("new $v[unknown];.tcl"),
        "{result}"
    );
    session.stop().await;
}

#[tokio::test]
async fn did_rename_files_removes_old_workspace_symbol() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("tcl-rename-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let old_path = root.join("moved-away.tcl");
    let new_path = root.join("moved.tcl");
    std::fs::write(&old_path, "proc moved_helper {} {}\n").unwrap();
    let old = format!("file://{}", old_path.display());
    let new = format!("file://{}", new_path.display());
    let mut session = Session::start().await;
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": format!("file://{}", root.display()), "name": "rename"}], "removed": []}}),
        )
        .await;
    wait_for_moved_helper(&mut session, &old).await;
    std::fs::rename(old_path, new_path).unwrap();
    session
        .notify(
            "workspace/didRenameFiles",
            json!({"files": [{"oldUri": old, "newUri": new}]}),
        )
        .await;
    wait_for_moved_helper(&mut session, &new).await;
    session.stop().await;
    std::fs::remove_dir_all(root).unwrap();
}

async fn wait_for_moved_helper(session: &mut Session, uri: &str) {
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let symbols = request(
                session,
                "workspace/symbol",
                json!({"query": "moved_helper"}),
            )
            .await;
            if let Some(rows) = symbols.as_array()
                && rows.len() == 1
                && rows[0]["location"]["uri"] == uri
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("workspace did not publish moved_helper at {uri}"));
}

#[tokio::test]
async fn logical_colon_namespace_refuses_unproved_public_rename() {
    let mut session = Session::start().await;
    let uri = "file:///rename-public/logical-colon.tcl";
    let collision = "file:///rename-public/logical-colon-collision.tcl";
    open(
        &mut session,
        &[
            (uri, "namespace eval 茶 {namespace eval : {}}\n"),
            (collision, "namespace eval 茶 {namespace eval box {}}\n"),
        ],
    )
    .await;
    let source = "namespace eval 茶 {namespace eval : {}}\n";
    let colon = source.find("eval :").unwrap() + "eval ".len();
    let column = u32::try_from(source[..colon].encode_utf16().count()).unwrap();
    let refused = rename_error(&mut session, uri, 0, column, "box").await;
    assert_eq!(
        refused["message"],
        "cannot prove the proposed original namespace spelling"
    );
    session.stop().await;
}
