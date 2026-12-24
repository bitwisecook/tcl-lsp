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
//! same analysis from either surface.

use std::path::{Path, PathBuf};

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
    let config_home = tcl_session::config_ini::user_config_path()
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

    tcl_catalogue::install_with!(&tcl_spectcl::core_surfaces::JIM)
        .expect("install the server's command surfaces");
    let cli = local::generate(&local::LocalRequest {
        file: main.clone(),
        root: workspace.0.clone(),
        position: serde_json::from_value(position).ok(),
        minimize: None,
        include_libraries: false,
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
        body.lines()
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
