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

//! `tcl-lsp.generateIssueReport` over the wire, against the in-process host
//! `tcl report` runs: one owner, so the same workspace and settings give the
//! same analysis from either surface, with observations from each session.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tcl_lsp_server::issue_report::{bundle_from_markdown, local, replay_view};

use crate::common::Lsp;

/// A scratch workspace, removed on drop.
struct Workspace(PathBuf);

impl Workspace {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "tcl-lsp-e2e-report-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("scratch workspace");
        Self(dir.canonicalize().expect("canonical workspace"))
    }

    fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("directory");
        std::fs::write(&path, text).expect("write");
        path
    }
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

impl Drop for Workspace {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A server on stdio as an editor runs it: rooted at the workspace, answering
/// `workspace/configuration` with nothing (as `tcl report` does), and reading
/// the same user `config.ini` the in-process host in this test process does.
fn editor_server(workspace: &Workspace) -> Lsp {
    let config_home = tcl_lsp_core::tcl_install::user_config_path()
        .and_then(|file| file.parent()?.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| workspace.0.join("no-config"));
    let config_home = config_home.to_string_lossy().into_owned();
    let mut lsp = Lsp::spawn_with_env(json!({}), &[("XDG_CONFIG_HOME", &config_home)]);
    lsp.set_client_capabilities(
        json!({ "workspace": { "configuration": true, "workspaceFolders": true } }),
    );
    lsp.initialize_at(&file_uri(&workspace.0));
    lsp
}

#[cfg(unix)]
#[test]
fn the_editor_command_and_the_cli_host_give_the_same_report() {
    let workspace = Workspace::new("identity");
    let main = workspace.write(
        "main.tcl",
        "lappend auto_path [file join [file dirname [info script]] pkgs]\n\
         source [file join [file dirname [info script]] lib util.tcl]\n\
         package require greeter 1.0\n\
         proc main {} { util::shout [greeter::hello world] }\n\
         main\n",
    );
    workspace.write(
        "lib/util.tcl",
        "namespace eval util {}\nproc util::shout {s} { return [string toupper $s] }\n",
    );
    workspace.write(
        "pkgs/greeter/pkgIndex.tcl",
        "package ifneeded greeter 1.2 [list source [file join $dir greeter.tcl]]\n",
    );
    workspace.write(
        "pkgs/greeter/greeter.tcl",
        "package provide greeter 1.2\nnamespace eval greeter {}\n\
         proc greeter::hello {who} { return \"hello $who\" }\n",
    );
    let text = std::fs::read_to_string(&main).expect("main.tcl");
    let position = json!({ "line": 3, "character": 15 });

    let mut lsp = editor_server(&workspace);
    let uri = file_uri(&main);
    lsp.open_ready(&uri, &text);
    let answer = lsp.execute_command(
        "tcl-lsp.generateIssueReport",
        json!([{ "uri": uri, "position": position }]),
    );
    let editor_bundle = &answer["bundle"];
    assert_eq!(editor_bundle["request"]["file"], "main.tcl", "{answer:#}");
    assert!(
        answer["notice"]
            .as_str()
            .is_some_and(|notice| notice.contains("Review it before posting")),
        "{answer:#}"
    );

    let cli = local::generate(&local::LocalRequest {
        file: main.clone(),
        root: workspace.0.clone(),
        position: serde_json::from_value(position).ok(),
        minimize: None,
        include_libraries: false,
        recorded_root: None,
    })
    .expect("the in-process report");

    let pretty =
        |bundle: &Value| serde_json::to_string_pretty(&replay_view(bundle)).expect("serialises");
    assert_eq!(pretty(editor_bundle), pretty(&cli.bundle));
    let comparable_markdown = |markdown: &str, bundle: &Value| {
        assert_eq!(bundle_from_markdown(markdown).as_ref(), Some(bundle));
        let (body, _) = markdown
            .rsplit_once("\n## Bundle\n")
            .expect("bundle section");
        let (before_index, after_heading) = body
            .split_once("\n## Saved index\n")
            .expect("saved index section");
        let (index, after_index) = after_heading
            .split_once("\n## Load tree\n")
            .expect("load tree section");
        assert!(index.contains(&serde_json::to_string_pretty(&bundle["index"]).unwrap()));
        before_index
            .lines()
            .chain(after_index.lines())
            .filter(|line| !line.starts_with("- **Generated:**"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        comparable_markdown(
            answer["markdown"].as_str().expect("markdown"),
            editor_bundle
        ),
        comparable_markdown(&cli.markdown, &cli.bundle)
    );
}

/// Every string the redactor rewrites; verbatim source (`text`, `written`)
/// is skipped.
fn rewritten_strings<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a str>) {
    match value {
        Value::String(text) if !matches!(key, "text" | "written") => out.push(text),
        Value::Array(items) => items
            .iter()
            .for_each(|item| rewritten_strings(item, key, out)),
        Value::Object(map) => map
            .iter()
            .for_each(|(key, item)| rewritten_strings(item, key, out)),
        _ => {}
    }
}

/// The editor's "Generate Issue Report" names a definition outside the
/// workspace and home without its absolute path, as `tcl report` does
/// (#3059).
#[cfg(unix)]
#[test]
fn the_editor_report_keeps_no_outside_definition_path() {
    let workspace = Workspace::new("outside-definition");
    let outside = Workspace::new("outside-library");
    outside.write(
        "tclIndex",
        "# Tcl autoload index file, version 2.0\n\
         set auto_index(external_probe) [list source [file join $dir external.tcl]]\n",
    );
    outside.write("external.tcl", "proc external_probe {} {}\n");
    let text = format!(
        "lappend auto_path {{{}}}\nexternal_probe\n",
        outside.0.display()
    );
    let main = workspace.write("main.tcl", &text);

    let mut lsp = editor_server(&workspace);
    let uri = file_uri(&main);
    lsp.open_ready(&uri, &text);
    let answer = lsp.execute_command(
        "tcl-lsp.generateIssueReport",
        json!([{ "uri": uri, "position": { "line": 1, "character": 0 } }]),
    );
    let outside = outside.0.to_str().expect("UTF-8 fixture path");
    let mut strings = Vec::new();
    rewritten_strings(&answer["bundle"], "", &mut strings);
    let leaked: Vec<_> = strings
        .iter()
        .filter(|s| s.contains(outside) || s.contains("file://"))
        .collect();
    assert!(leaked.is_empty(), "{leaked:?}");
    let definition = &answer["bundle"]["outputs"]["definition"];
    assert!(
        definition.to_string().contains("[external]/"),
        "{definition:#}"
    );
    let markdown = answer["markdown"].as_str().expect("markdown");
    assert!(
        !markdown.contains(&format!("file://{outside}")),
        "{markdown}"
    );
    assert!(
        answer["bundle"]["outputs"]["references"]
            .as_array()
            .is_some_and(|refs| refs.iter().any(|r| r["uri"]
                .as_str()
                .is_some_and(|u| u.starts_with("[external]/")))),
        "{answer:#}"
    );
}

#[test]
fn a_document_the_server_cannot_read_answers_null() {
    let workspace = Workspace::new("missing");
    let mut lsp = editor_server(&workspace);
    let missing = file_uri(&workspace.0.join("no-such-file.tcl"));
    let answer = lsp.execute_command("tcl-lsp.generateIssueReport", json!([{ "uri": missing }]));
    assert_eq!(answer, Value::Null);
    let malformed = lsp.execute_command("tcl-lsp.generateIssueReport", json!(["not an object"]));
    assert_eq!(malformed, Value::Null);
}

#[test]
fn editor_source_actions_show_live_index_status_and_reports() {
    let workspace = Workspace::new("editor-index-actions");
    let text = "puts {live report}\n";
    let main = workspace.write("main.tcl", text);
    let root = tcl_lsp_server::canonical_file_uri(&workspace.0).unwrap();
    let uri = tcl_lsp_server::canonical_file_uri(&main).unwrap();
    let cache = workspace.0.join("cache");
    let temp = workspace.0.join("temp");
    std::fs::create_dir(&temp).unwrap();
    let mut lsp = Lsp::spawn_with_env(
        json!({}),
        &[
            ("TCL_LSP_INDEX_CACHE_DIR", cache.to_str().unwrap()),
            ("TMPDIR", temp.to_str().unwrap()),
        ],
    );
    lsp.request(
        "initialize",
        json!({
            "rootUri": root,
            "workspaceFolders": [{"uri": root, "name": "editor"}],
            "initializationOptions": {"indexCodeActions": true},
            "capabilities": {"window": {"showDocument": {"support": true}}},
        }),
    );
    lsp.notify("initialized", json!({}));
    lsp.open_ready(uri.as_str(), text);
    let range = json!({
        "start": {"line": 0, "character": 0},
        "end": {"line": 0, "character": 0},
    });
    let actions = lsp.code_actions(uri.as_str(), range.clone(), json!([]));
    assert!(actions.as_array().is_some_and(|actions| {
        actions
            .iter()
            .any(|action| action["kind"] == "source.tcl.index")
    }));
    let source_actions = lsp.request(
        "textDocument/codeAction",
        json!({
            "textDocument": {"uri": uri},
            "range": range,
            "context": {"diagnostics": [], "only": ["source"], "triggerKind": 1}
        }),
    );
    let find_command = |name: &str| {
        source_actions
            .as_array()
            .unwrap_or_else(|| panic!("no source actions: {source_actions}"))
            .iter()
            .find(|action| action["command"]["command"] == name)
            .unwrap_or_else(|| panic!("missing {name}: {source_actions}"))
    };
    let automatic = lsp.request(
        "textDocument/codeAction",
        json!({
            "textDocument": {"uri": uri},
            "range": range,
            "context": {"diagnostics": [], "only": ["source"], "triggerKind": 2}
        }),
    );
    assert!(!automatic.to_string().contains("source.tcl.index"));
    find_command("tcl-lsp.rebuildWorkspaceIndex");
    let clear = find_command("tcl-lsp.dropIndexes");
    let since = lsp.server_requests().len();
    assert_eq!(
        lsp.execute_command("tcl-lsp.dropIndexes", clear["command"]["arguments"].clone()),
        Value::Null
    );
    lsp.await_server_request("window/showMessageRequest", Duration::from_secs(5), since);

    for name in ["tcl-lsp.indexStatus", "tcl-lsp.generateIssueReport"] {
        let args = find_command(name)["command"]["arguments"].clone();
        let since = lsp.server_requests().len();
        let answer = lsp.execute_command(name, args);
        let show = lsp.await_server_request("window/showDocument", Duration::from_secs(5), since);
        let shown: tower_lsp_server::ls_types::Uri =
            serde_json::from_value(show["params"]["uri"].clone()).unwrap();
        let file = shown.to_file_path().unwrap();
        let content = std::fs::read_to_string(&file).unwrap();
        if name == "tcl-lsp.indexStatus" {
            assert_eq!(serde_json::from_str::<Value>(&content).unwrap(), answer);
        } else {
            assert_eq!(
                bundle_from_markdown(&content),
                Some(answer["bundle"].clone())
            );
            assert!(answer["bundle"]["index"].is_object());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
}

#[test]
fn shutdown_cancels_a_pending_index_clear_confirmation() {
    let workspace = Workspace::new("pending-index-clear");
    let cache = workspace.0.join("cache");
    let mut lsp = Lsp::spawn_with_env(
        json!({}),
        &[("TCL_LSP_INDEX_CACHE_DIR", cache.to_str().unwrap())],
    );
    let root = tcl_lsp_server::canonical_file_uri(&workspace.0).unwrap();
    lsp.initialize_at(root.as_str());
    lsp.hold_message_action_replies();
    let id = lsp.send_request_no_wait(
        "workspace/executeCommand",
        json!({"command": "tcl-lsp.dropIndexes", "arguments": [{"confirm": true}]}),
    );
    lsp.await_server_request("window/showMessageRequest", Duration::from_secs(5), 0);

    lsp.request_timeout("shutdown", Value::Null, Duration::from_secs(3));
    let response = lsp.await_response(id, "pending clear", Duration::from_secs(3));
    assert_eq!(response.get("result"), Some(&Value::Null), "{response}");
}

#[test]
fn editor_index_status_gives_a_path_to_clients_without_show_document() {
    let workspace = Workspace::new("editor-index-status-path");
    let temp = workspace.0.join("temp");
    std::fs::create_dir(&temp).unwrap();
    let mut lsp = Lsp::spawn_with_env(json!({}), &[("TMPDIR", temp.to_str().unwrap())]);
    lsp.set_client_capabilities(json!({}));
    let root = tcl_lsp_server::canonical_file_uri(&workspace.0).unwrap();
    lsp.initialize_at(root.as_str());

    let answer = lsp.execute_command("tcl-lsp.indexStatus", json!([{"open": true}]));
    let notice =
        lsp.await_matching_notification("window/showMessage", Duration::from_secs(5), |note| {
            note["params"]["message"]
                .as_str()
                .is_some_and(|message| message.starts_with("Open "))
        });
    let path = notice["params"]["message"]
        .as_str()
        .and_then(|message| {
            message
                .strip_prefix("Open ")?
                .strip_suffix(" in your editor.")
        })
        .expect("the report location");
    let report = std::fs::read_to_string(path).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&report).unwrap(), answer);
    assert!(
        lsp.server_requests()
            .iter()
            .all(|request| request["method"] != "window/showDocument")
    );
}
