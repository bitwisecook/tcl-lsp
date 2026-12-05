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
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use support::Session;

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-refinement-{label}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&root).unwrap();
    root
}

fn uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

async fn configure(session: &mut Session, settings: Value, expected_cross: bool) {
    let dialect = settings["dialect"].clone();
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings":{"tclLsp":settings}}),
        )
        .await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let reply = session
            .request(
                "workspace/executeCommand",
                json!({"command":"tcl-lsp.getEffectiveConfig","arguments":[""]}),
            )
            .await;
        if reply["result"]["features"]["crossFileResolution"] == expected_cross
            && reply["result"]["dialect"] == dialect
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "configuration did not settle: {reply}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn add_folder(session: &mut Session, root: &Path) {
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event":{"added":[{"uri":uri(root),"name":"refinement"}],"removed":[]}}),
        )
        .await;
}

async fn report(session: &mut Session, uri: &str) -> Value {
    session
        .request(
            "textDocument/diagnostic",
            json!({"textDocument":{"uri":uri}}),
        )
        .await
}

fn has(report: &Value, code: &str) -> bool {
    report["result"]["items"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["code"] == code))
}

async fn await_codes(session: &mut Session, uri: &str, present: &[&str], absent: &[&str]) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let reply = report(session, uri).await;
        if reply["result"]["items"].is_array()
            && present.iter().all(|code| has(&reply, code))
            && absent.iter().all(|code| !has(&reply, code))
        {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "diagnostics did not settle: {reply}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn foreign_math_function_tail_does_not_resolve_native_lookup() {
    for enabled in [false, true] {
        let mut session = Session::start().await;
        configure(
            &mut session,
            json!({"dialect":"tcl8.6","features":{"crossFileResolution":enabled}}),
            enabled,
        )
        .await;
        session
            .open(
                "file:///foreign-math-provider.tcl",
                "namespace eval helpers { proc Pi {} { return 3.14159 } }\n",
                "tcl8.6",
            )
            .await;
        let caller = "file:///foreign-math-caller.tcl";
        session.open(caller, "expr {Pi()}\n", "tcl8.6").await;
        let reply = report(&mut session, caller).await;
        let items = reply["result"]["items"]
            .as_array()
            .expect("full diagnostic report");
        assert!(
            items
                .iter()
                .any(|d| d["code"] == "W123" && d["data"]["subject"]["reportingName"] == "Pi"),
            "crossFileResolution={enabled}: {reply}"
        );
        session.stop().await;
    }
}

#[tokio::test]
async fn never_opened_disk_provider_is_indexed_and_removed_on_delete() {
    let root = scratch("disk");
    let provider = root.join("provider.tcl");
    fs::write(&provider, "proc helper {x y} { return $x }\n").unwrap();
    let caller = uri(&root.join("caller.tcl"));
    let mut session = Session::start().await;
    configure(
        &mut session,
        json!({"dialect":"tcl","features":{"crossFileResolution":true}}),
        true,
    )
    .await;
    add_folder(&mut session, &root).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let reply = session
            .request("workspace/symbol", json!({"query":"helper"}))
            .await;
        if reply["result"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|item| item["name"] == "helper" && item["location"]["uri"] == uri(&provider))
        }) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "provider not indexed: {reply}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    session.open(&caller, "helper foo bar\n", "tcl").await;
    await_codes(&mut session, &caller, &[], &["W123"]).await;
    session.change(&caller, "helper a b c\n", 2).await;
    await_codes(&mut session, &caller, &["E003"], &["W123"]).await;
    fs::remove_file(&provider).unwrap();
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes":[{"uri":uri(&provider),"type":3}]}),
        )
        .await;
    await_codes(&mut session, &caller, &["W123"], &["E003"]).await;
    session.stop().await;
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn package_source_command_requires_an_inherited_package_edge() {
    let root = scratch("package");
    let library = root.join("mylib");
    let modules = root.join("lib");
    fs::create_dir_all(&library).unwrap();
    fs::create_dir_all(&modules).unwrap();
    fs::write(
        library.join("pkgIndex.tcl"),
        "package ifneeded mylib 1.0 [list source [file join $dir mylib.tcl]]\n",
    )
    .unwrap();
    fs::write(
        library.join("mylib.tcl"),
        "package provide mylib 1.0\nproc draw_widget {w} {}\n",
    )
    .unwrap();
    let module = uri(&modules.join("util.tcl"));
    let app = uri(&root.join("app.tcl"));
    let mut session = Session::start().await;
    configure(
        &mut session,
        json!({"dialect":"tcl8.6","libraryPaths":[root.to_string_lossy()]}),
        false,
    )
    .await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let reply = session
            .request(
                "workspace/executeCommand",
                json!({"command":"tcl-lsp.getEffectiveConfig","arguments":[""]}),
            )
            .await;
        if reply["result"]["library_paths"]
            .as_array()
            .is_some_and(|paths| paths.iter().any(|p| p.as_str() == root.to_str()))
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "library paths did not settle: {reply}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    add_folder(&mut session, &root).await;
    session.open(&module, "draw_widget .w\n", "tcl8.6").await;
    await_codes(&mut session, &module, &["W123"], &[]).await;
    session
        .open(
            &app,
            "package require mylib\nsource lib/util.tcl\n",
            "tcl8.6",
        )
        .await;
    await_codes(&mut session, &module, &[], &["W123"]).await;
    session.stop().await;
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn autoload_commands_require_a_matching_index() {
    let root = scratch("autoload");
    let library = root.join("rbc");
    fs::create_dir_all(&library).unwrap();
    fs::write(
        library.join("graph.tcl"),
        "proc Rbc_ActiveLegend {graph} {}\nproc Rbc_ZoomStack {graph args} {}\n",
    )
    .unwrap();
    fs::write(library.join("tclIndex"), "# Tcl autoload index file, version 2.0\nset auto_index(Rbc_ActiveLegend) [list source [file join $dir graph.tcl]]\nset auto_index(Rbc_ZoomStack) [list source [file join $dir graph.tcl]]\n").unwrap();
    let caller = "file:///autoload-refinement-caller.tcl";
    let mut empty = Session::start().await;
    empty
        .open(caller, "Rbc_ActiveLegend .g\nRbc_ZoomStack .g\n", "tcl")
        .await;
    await_codes(&mut empty, caller, &["W123"], &[]).await;
    empty.stop().await;
    let mut indexed = Session::start().await;
    configure(
        &mut indexed,
        json!({"dialect":"tcl8.6","libraryPaths":[root.to_string_lossy()]}),
        false,
    )
    .await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let reply = indexed
            .request(
                "workspace/executeCommand",
                json!({"command":"tcl-lsp.getEffectiveConfig","arguments":[""]}),
            )
            .await;
        if reply["result"]["library_paths"]
            .as_array()
            .is_some_and(|paths| paths.iter().any(|p| p.as_str() == root.to_str()))
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "library paths did not settle: {reply}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    for (single_uri, source) in [
        (
            "file:///autoload-refinement-active.tcl",
            "Rbc_ActiveLegend .g\n",
        ),
        ("file:///autoload-refinement-zoom.tcl", "Rbc_ZoomStack .g\n"),
    ] {
        indexed.open(single_uri, source, "tcl").await;
        await_codes(&mut indexed, single_uri, &[], &["W123"]).await;
    }
    indexed
        .open(caller, "Rbc_ActiveLegend .g\nRbc_ZoomStack .g\n", "tcl")
        .await;
    await_codes(&mut indexed, caller, &[], &["W123"]).await;
    let typo = "file:///autoload-refinement-typo.tcl";
    indexed.open(typo, "Rbc_ActveLegend .g\n", "tcl8.6").await;
    await_codes(&mut indexed, typo, &["W123"], &[]).await;
    indexed.stop().await;
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn a_procedure_calling_another_documents_procedure_is_declared_whatever_the_opening_order() {
    let caller = "file:///declared-chain/caller.tcl";
    let mut session = Session::start().await;
    configure(
        &mut session,
        json!({"dialect":"tcl8.6","features":{"crossFileResolution":true}}),
        true,
    )
    .await;
    // `mid` preserves the command world only once `base` is declared to its
    // document, and only then is `mid` declared to the caller: a call to an
    // undeclared procedure could define `nosuch`.
    session.open(caller, "mid a\nnosuch\n", "tcl8.6").await;
    session
        .open(
            "file:///declared-chain/mid.tcl",
            "proc mid {y} { base $y }\n",
            "tcl8.6",
        )
        .await;
    session
        .open(
            "file:///declared-chain/base.tcl",
            "proc base {x} { return $x }\n",
            "tcl8.6",
        )
        .await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let reply = report(&mut session, caller).await;
        if reply["result"]["items"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|d| d["code"] == "W123" && d["data"]["subject"]["reportingName"] == "nosuch")
        }) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "`mid` was not declared to the caller: {reply}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    session.stop().await;
}
