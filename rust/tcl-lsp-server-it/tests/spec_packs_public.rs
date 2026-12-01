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

use std::{fs, path::Path, path::PathBuf, time::SystemTime};

use serde_json::{Value, json};
use support::Session;

const PACK: &str = "speclib wishpack 1 {\n    command wishcmd {\n        arity 1..\n        arg 0 -role Value\n        arg 1 -role VarWrite\n    }\n}\n";

fn scratch_dir() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "tcl-lsp-spec-packs-public-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("create temporary workspace");
    path
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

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
            matches!(
                error.pointer("/data/reason").and_then(Value::as_str),
                Some("pending" | "cancelled")
            )
        }) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "diagnostics stayed pending"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            continue;
        }
        assert!(
            response.get("error").is_none(),
            "diagnostic response: {response}"
        );
        return response["result"]["items"]
            .as_array()
            .expect("diagnostic items")
            .clone();
    }
}

fn has_w123(items: &[Value], command: &str) -> bool {
    items.iter().any(|item| {
        item["code"] == "W123"
            && item["message"]
                .as_str()
                .is_some_and(|message| message.contains(command))
    })
}

async fn wait_for_effective_config(
    session: &mut Session,
    uri: &str,
    ready: impl Fn(&Value) -> bool,
) -> Value {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let response = session
            .request(
                "workspace/executeCommand",
                json!({"command": "tcl-lsp.getEffectiveConfig", "arguments": [uri]}),
            )
            .await;
        assert!(
            response.get("error").is_none(),
            "effective config: {response}"
        );
        if ready(&response["result"]) {
            return response["result"].clone();
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "effective config did not settle: {response}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

async fn add_workspace_folder(session: &mut Session, root: &Path, uri: &str) {
    let folder = file_uri(root);
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": folder, "name": "spec-pack"}], "removed": []}}),
        )
        .await;
    wait_for_effective_config(session, uri, |config| config["folder_uri"] == folder).await;
}

async fn create_workspace_pack(session: &mut Session, root: &Path, uri: &str) {
    let pack = root.join(".tcl-lsp/wishpack.tclspec");
    fs::create_dir_all(pack.parent().unwrap()).unwrap();
    fs::write(&pack, PACK).unwrap();
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": file_uri(&pack), "type": 1}]}),
        )
        .await;
    wait_for_effective_config(session, uri, |config| {
        config["spec_packs_loaded"].as_array().is_some_and(|packs| {
            packs
                .iter()
                .any(|pack| pack["name"] == "wishpack" && pack["tier"] == "workspace")
        })
    })
    .await;
}

async fn assert_constant_list_fold(session: &mut Session, uri: &str) {
    let optimised = session
        .request(
            "workspace/executeCommand",
            json!({"command": "tcl-lsp.optimiseDocument", "arguments": [uri, "full"]}),
        )
        .await;
    assert!(
        optimised.get("error").is_none(),
        "optimiseDocument: {optimised}"
    );
    assert!(
        optimised["result"]["source"]
            .as_str()
            .is_some_and(|source| source.contains("puts 3")),
        "{optimised}"
    );
    assert!(
        optimised["result"]["optimisations"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["code"] == "O129")),
        "pack-backed document still receives compiler rewrites: {optimised}"
    );
}

const WISH_SOURCE: &str = concat!(
    "#!/usr/bin/wish\n",
    "# tcl-dialect: tk\n",
    "wishcmd {1 2} a\n",
    "puts [llength [list a b c]]\n",
);

#[tokio::test]
async fn a_wish_document_reads_the_workspace_packs_like_any_other() {
    let root = scratch_dir();
    let uri = file_uri(&root.join("app.tk"));
    let mut session = Session::start().await;
    add_workspace_folder(&mut session, &root, &uri).await;
    create_workspace_pack(&mut session, &root, &uri).await;
    session.open(&uri, WISH_SOURCE, "tcl").await;
    let effective = wait_for_effective_config(&mut session, &uri, |_| true).await;
    assert_eq!(effective["dialect"], "tk");
    let items = diagnostics(&mut session, &uri).await;
    assert!(
        !has_w123(&items, "wishcmd"),
        "workspace command is known: {items:?}"
    );

    assert_constant_list_fold(&mut session, &uri).await;
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn syncing_a_workspace_pack_makes_an_open_document_analyzable() {
    let root = scratch_dir();
    let mut session = Session::start().await;
    let caller = file_uri(&root.join("open-before-pack.tcl"));
    add_workspace_folder(&mut session, &root, &caller).await;
    session.open(&caller, WISH_SOURCE, "tcl").await;
    let before = diagnostics(&mut session, &caller).await;
    assert!(
        has_w123(&before, "wishcmd"),
        "control before pack load: {before:?}"
    );

    create_workspace_pack(&mut session, &root, &caller).await;
    let after = diagnostics(&mut session, &caller).await;
    assert!(
        !has_w123(&after, "wishcmd"),
        "open document sees the loaded pack: {after:?}"
    );
    assert_constant_list_fold(&mut session, &caller).await;
    session.stop().await;
    fs::remove_dir_all(root).ok();
}
