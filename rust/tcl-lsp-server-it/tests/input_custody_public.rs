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

use std::{fs, path::PathBuf, time::SystemTime};

use serde_json::{Value, json};
use support::Session;

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response["result"].clone()
}

#[tokio::test]
async fn file_rename_uses_the_latest_source_and_client_version() {
    let main = "file:///rename-custody/main.tcl";
    let old = "file:///rename-custody/old.tcl";
    let new = "file:///rename-custody/new.tcl";
    let params = json!({"files": [{"oldUri": old, "newUri": new}]});
    let mut session = Session::start().await;
    session
        .open_version(main, "source old.tcl\n", "tcl8.6", 3)
        .await;
    let first = request(&mut session, "workspace/willRenameFiles", params.clone()).await;
    assert_eq!(
        first["documentChanges"][0]["textDocument"],
        json!({"uri": main, "version": 3})
    );
    assert_eq!(
        first["documentChanges"][0]["edits"][0]["newText"],
        "new.tcl"
    );

    session
        .change(main, "# moved down\nsource old.tcl\n", 4)
        .await;
    let updated = request(&mut session, "workspace/willRenameFiles", params.clone()).await;
    assert_eq!(
        updated["documentChanges"][0]["textDocument"],
        json!({"uri": main, "version": 4})
    );
    let edits = updated["documentChanges"][0]["edits"].as_array().unwrap();
    assert_eq!(edits.len(), 1, "{updated}");
    assert_eq!(
        edits[0]["range"]["start"],
        json!({"line": 1, "character": 7})
    );
    assert_eq!(edits[0]["newText"], "new.tcl");

    session.change(main, "source different.tcl\n", 5).await;
    let withdrawn = request(&mut session, "workspace/willRenameFiles", params).await;
    assert!(withdrawn.is_null(), "{withdrawn}");
    session.stop().await;
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("tcl-closed-custody-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }

    fn uri(&self, file: &str) -> String {
        format!("file://{}", self.0.join(file).display())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn autoload_definition_follows_the_saved_provider_after_it_changes() {
    let scratch = Scratch::new();
    let library = scratch.0.join("lib");
    fs::create_dir(&library).unwrap();
    let provider = "lib/provider.tcl";
    let definition = scratch.uri(provider);
    fs::write(scratch.0.join(provider), "proc custody_provider {} {}\n").unwrap();
    fs::write(library.join("tclIndex"), "# Tcl autoload index file, version 2.0\nset auto_index(custody_provider) [list source [file join $dir provider.tcl]]\n").unwrap();

    let mut session = Session::start().await;
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": format!("file://{}", scratch.0.display()), "name": "input-custody"}], "removed": []}}),
        )
        .await;
    let caller_uri = scratch.uri("caller.tcl");
    let caller = format!(
        "lappend auto_path {{{}}}\ncustody_provider\n",
        library.display()
    );
    session.open(&caller_uri, &caller, "tcl8.6").await;
    let params = json!({
        "textDocument": {"uri": caller_uri},
        "position": {"line": 1, "character": 0}
    });
    let first = request(&mut session, "textDocument/definition", params.clone()).await;
    assert_eq!(first[0]["uri"], definition, "{first}");
    assert_eq!(first[0]["range"]["start"]["line"], 0, "{first}");

    fs::write(scratch.0.join(provider), "proc replaced_header {} {}\n").unwrap();
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({
                "changes": [{"uri": definition, "type": 2}]
            }),
        )
        .await;
    let withdrawn = request(&mut session, "textDocument/definition", params).await;
    assert!(
        withdrawn.is_null() || withdrawn.as_array().is_some_and(Vec::is_empty),
        "{withdrawn}"
    );
    session.stop().await;
}
