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

//! The server, hosted in-process, answering one issue-report request.
//!
//! `tcl report` runs the real [`Backend`] behind an [`LspService`] and
//! speaks LSP to it as an editor would: `initialize` with the workspace as
//! its one folder, `initialized`, `didOpen` of the named file, then
//! `workspace/executeCommand` with [`super::COMMAND`]. Nothing about the
//! report is computed here, so it is the bundle an editor would get.

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tower::{Service as _, ServiceExt as _};
use tower_lsp_server::jsonrpc::{Request, Response};
use tower_lsp_server::ls_types::Position;
use tower_lsp_server::{ClientSocket, LspService};

use crate::Backend;
use crate::vfs::{DirEntry, Metadata, NativeStore, SourceStore};
use tcl_lsp_core::vfs::lexically_normalise;

/// Worker stack size, as the server binary sets it: capped analyser recursion
/// still needs more than Tokio's default.
const WORKER_STACK_SIZE: usize = 64 * 1024 * 1024;

/// What `tcl report` asks the server for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRequest {
    /// The named file, absolute; a directory reports on the workspace alone.
    pub file: PathBuf,
    /// The workspace root, absolute; the one workspace folder.
    pub root: PathBuf,
    /// The LSP position (0-based line, UTF-16 character).
    pub position: Option<Position>,
    /// A diagnostic code to minimise the file for.
    pub minimize: Option<String>,
    /// Include library files' text, not just their path and hash.
    pub include_libraries: bool,
    /// Where the workspace stood when the report being replayed was made, if
    /// the report shows it. The server then sees the files of `root` there,
    /// so an absolute path in a script reaches the file it reached before.
    pub recorded_root: Option<PathBuf>,
}

impl LocalRequest {
    /// The root and the file as the server is to see them.
    fn shown(&self) -> (PathBuf, PathBuf) {
        match (&self.recorded_root, self.file.strip_prefix(&self.root)) {
            (Some(shown), Ok(relative)) if relative.as_os_str().is_empty() => {
                (shown.clone(), shown.clone())
            }
            (Some(shown), Ok(relative)) => (shown.clone(), shown.join(relative)),
            _ => (self.root.clone(), self.file.clone()),
        }
    }
}

/// The native filesystem with the directory `stored` seen as `shown`.
#[derive(Debug)]
struct MovedStore {
    shown: PathBuf,
    stored: PathBuf,
}

impl MovedStore {
    fn stored(&self, path: &Path) -> PathBuf {
        lexically_normalise(path)
            .strip_prefix(&self.shown)
            .map_or_else(|_| path.to_path_buf(), |rest| self.stored.join(rest))
    }

    fn shown(&self, path: PathBuf) -> PathBuf {
        path.strip_prefix(&self.stored)
            .map(|rest| self.shown.join(rest))
            .unwrap_or(path)
    }
}

impl SourceStore for MovedStore {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        NativeStore.read(&self.stored(path))
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        NativeStore.read_to_string(&self.stored(path))
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        let mut entries = NativeStore.read_dir(&self.stored(path))?;
        for entry in &mut entries {
            entry.path = self.shown(std::mem::take(&mut entry.path));
        }
        Ok(entries)
    }

    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        NativeStore.metadata(&self.stored(path))
    }

    fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        NativeStore.write(&self.stored(path), contents)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        NativeStore.create_dir_all(&self.stored(path))
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        NativeStore
            .canonicalize(&self.stored(path))
            .map(|real| self.shown(real))
    }
}

/// The server's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalReport {
    /// The report file.
    pub markdown: String,
    /// The machine-readable bundle the Markdown ends with.
    pub bundle: Value,
}

/// Run the server in-process and return its report for `request`.
///
/// # Errors
///
/// A message when the file cannot be read, a path cannot be a URI, or the
/// server does not answer.
pub fn generate(request: &LocalRequest) -> Result<LocalReport, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(WORKER_STACK_SIZE)
        .build()
        .map_err(|err| format!("cannot start the runtime: {err}"))?;
    let result = runtime.block_on(drive(request));
    // Not `drop`: that would wait for every blocking task the session left
    // running (issue #2021).
    runtime.shutdown_background();
    result
}

/// The editor's half of the conversation: no settings of its own, and
/// nothing to say to anything else the server asks.
fn answer_as_a_bare_editor(socket: ClientSocket) {
    let (mut from_server, mut to_server) = socket.split();
    crate::rt::spawn(async move {
        while let Some(message) = from_server.next().await {
            let (method, id, params) = message.into_parts();
            let Some(id) = id else {
                continue;
            };
            let answer = if method == "workspace/configuration" {
                let items = params
                    .as_ref()
                    .and_then(|p| p.get("items"))
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                Value::Array(vec![json!({}); items])
            } else {
                Value::Null
            };
            if to_server.send(Response::from_ok(id, answer)).await.is_err() {
                break;
            }
        }
    });
}

/// The text of the document the report describes. A folder is reported on
/// without one: its environment and settings alone.
fn document_text(request: &LocalRequest) -> Result<Option<String>, String> {
    if request.file.is_dir() {
        return Ok(None);
    }
    NativeStore
        .read_source(&request.file)
        .map(|(text, _)| Some(text))
        .map_err(|err| format!("{}: {err}", request.file.display()))
}

async fn drive(request: &LocalRequest) -> Result<LocalReport, String> {
    let text = document_text(request)?;
    let (root, file) = request.shown();
    let file_uri = crate::canonical_file_uri(&file)
        .ok_or_else(|| format!("{}: not a file path", request.file.display()))?;
    let root_uri = crate::canonical_file_uri(&root)
        .ok_or_else(|| format!("{}: not a directory path", request.root.display()))?;
    let language_id = tcl_registry::dialect_from_extension(file_uri.as_str()).unwrap_or("tcl");

    let store: Arc<dyn SourceStore> = if root == request.root {
        Arc::new(NativeStore)
    } else {
        Arc::new(MovedStore {
            shown: root.clone(),
            stored: request.root.clone(),
        })
    };
    let (mut service, socket) =
        LspService::new(move |client| Backend::with_store(client, Arc::clone(&store)));
    answer_as_a_bare_editor(socket);

    let folder_name = root.file_name().map_or_else(
        || "workspace".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let mut next_id = 0_i64;
    let mut call =
        async |service: &mut LspService<Backend>, method: &'static str, params: Value| {
            next_id += 1;
            let request = Request::build(method).params(params).id(next_id).finish();
            let response = service
                .ready()
                .await
                .map_err(|err| format!("{method}: {err}"))?
                .call(request)
                .await
                .map_err(|err| format!("{method}: {err}"))?;
            match response.map(Response::into_parts) {
                Some((_, Ok(result))) => Ok(result),
                Some((_, Err(err))) => Err(format!("{method}: {}", err.message)),
                None => Ok(Value::Null),
            }
        };
    let notify = async |service: &mut LspService<Backend>, method: &'static str, params: Value| {
        let notification = Request::build(method).params(params).finish();
        if let Ok(ready) = service.ready().await {
            let _ = ready.call(notification).await;
        }
    };

    call(
        &mut service,
        "initialize",
        json!({
            "processId": std::process::id(),
            "rootUri": root_uri.as_str(),
            "workspaceFolders": [ { "uri": root_uri.as_str(), "name": folder_name } ],
            "capabilities": { "workspace": { "configuration": true, "workspaceFolders": true } },
            "clientInfo": { "name": "tcl report", "version": tcl_version::VERSION },
        }),
    )
    .await?;
    notify(&mut service, "initialized", json!({})).await;
    if let Some(text) = text {
        notify(
            &mut service,
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": file_uri.as_str(),
                    "languageId": language_id,
                    "version": 1,
                    "text": text,
                }
            }),
        )
        .await;
        // An editor diagnoses what it opens, so the report describes a
        // diagnosed revision here too, whatever the debounced publish has
        // reached by then.
        let pull = json!({ "textDocument": { "uri": file_uri.as_str() } });
        call(&mut service, "textDocument/diagnostic", pull).await?;
    }
    let answer = call(
        &mut service,
        "workspace/executeCommand",
        json!({
            "command": super::COMMAND,
            "arguments": [ {
                "uri": file_uri.as_str(),
                "position": request.position,
                "minimize": request.minimize,
                "includeLibraries": request.include_libraries,
            } ],
        }),
    )
    .await?;
    let _ = call(&mut service, "shutdown", Value::Null).await;

    let markdown = answer
        .get("markdown")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{}: the server could not read it", request.file.display()))?
        .to_owned();
    let bundle = answer.get("bundle").cloned().unwrap_or(Value::Null);
    Ok(LocalReport { markdown, bundle })
}

/// The LSP position of 1-based `line` and `column` (in characters) in
/// `text`. A column past the end of its line stops at the end.
#[must_use]
pub fn lsp_position(text: &str, line: u32, column: u32) -> Position {
    let line = line.saturating_sub(1);
    let row = text.split('\n').nth(line as usize).unwrap_or_default();
    let character = row
        .chars()
        .take(column.saturating_sub(1) as usize)
        .map(char::len_utf16)
        .sum::<usize>();
    Position::new(line, u32::try_from(character).unwrap_or(u32::MAX))
}

/// The 1-based line and column (in characters) of an LSP `position`: the
/// inverse of [`lsp_position`].
#[must_use]
pub fn line_column(text: &str, position: Position) -> (u32, u32) {
    let row = text
        .split('\n')
        .nth(position.line as usize)
        .unwrap_or_default();
    let mut units = 0_u32;
    let mut column = 1_u32;
    for c in row.chars() {
        if units >= position.character {
            break;
        }
        units += u32::try_from(c.len_utf16()).unwrap_or(1);
        column += 1;
    }
    (position.line + 1, column)
}

/// A replay's workspace: the request to run against it, and where the
/// reporter's user configuration file was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    /// The report to run again.
    pub request: LocalRequest,
    /// The directory to use as `XDG_CONFIG_HOME`, so the replay reads the
    /// reporter's user `config.ini` and not the replaying user's.
    pub config_home: PathBuf,
}

/// Write every file `bundle` carries under `workspace`, an empty stand-in
/// for each binary it lists, and its user configuration under
/// `config_home`, and return the request that replays it.
///
/// Only workspace-relative paths are written; a path that is absolute or
/// climbs out of the workspace is refused rather than followed.
///
/// # Errors
///
/// A message when the bundle is not a report, names an unsafe path, or a file
/// cannot be written.
pub fn materialise(bundle: &Value, workspace: &Path, config_home: &Path) -> Result<Replay, String> {
    if bundle.get("schema").and_then(Value::as_u64) != Some(super::SCHEMA) {
        return Err("not a tcl-lsp issue report this version can replay".to_owned());
    }
    let write = |relative: &str, text: &str| -> Result<PathBuf, String> {
        let path = inside(workspace, relative)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    };
    let nodes = bundle["loadTree"]["nodes"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    for node in nodes {
        let path = node["path"].as_str();
        match (node["kind"].as_str(), path, node["text"].as_str()) {
            (Some("workspace" | "index"), Some(path), Some(text)) => {
                write(path, text)?;
            }
            (Some("binary"), Some(path), _) => {
                write(path, "")?;
            }
            _ => {}
        }
    }
    let files = bundle["settings"]["files"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    for file in files {
        let ini = file["ini"].as_str().unwrap_or_default();
        match (file["layer"].as_str(), file["path"].as_str()) {
            (Some("project"), Some(path)) => {
                write(path, ini)?;
            }
            (Some("user"), _) => {
                let dir = config_home.join("tcl-lsp");
                std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                std::fs::write(dir.join("config.ini"), ini)
                    .map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            _ => {}
        }
    }
    let request = &bundle["request"];
    let file = request["file"]
        .as_str()
        .ok_or("the report names no file")
        .and_then(|f| inside(workspace, f).map_err(|_| "the report's file is not relative"))?;
    if !file.exists() {
        return Err(format!(
            "the report does not carry {}",
            request["file"].as_str().unwrap_or_default()
        ));
    }
    Ok(Replay {
        request: LocalRequest {
            file,
            root: workspace.to_path_buf(),
            position: serde_json::from_value(request["position"].clone()).ok(),
            minimize: request["minimize"].as_str().map(str::to_owned),
            include_libraries: request["includeLibraries"].as_bool().unwrap_or(false),
            recorded_root: recorded_root(bundle),
        },
        config_home: config_home.to_path_buf(),
    })
}

/// The directory the workspace stood in, where a script shows it: a file of
/// the workspace, or a directory holding one of its package indexes, that a
/// script names by an absolute path. The paths the report itself gives are relative.
fn recorded_root(bundle: &Value) -> Option<PathBuf> {
    let list = |of: &str| {
        let items = bundle["loadTree"][of].as_array();
        items.map_or(&[][..], Vec::as_slice)
    };
    let nodes = list("nodes");
    let bare = |word: &str| word.trim_matches(['{', '}', '"']).to_owned();
    let root_of = |written: &str, relative: &str| {
        let root = written.strip_suffix(relative)?.strip_suffix('/')?;
        (!root.is_empty() && Path::new(root).is_absolute()).then(|| PathBuf::from(root))
    };
    let from_edges = list("edges").iter().find_map(|edge| {
        let node = nodes.get(usize::try_from(edge["to"].as_u64()?).ok()?)?;
        if !matches!(node["kind"].as_str(), Some("workspace" | "binary")) {
            return None;
        }
        root_of(&bare(edge["written"].as_str()?), node["path"].as_str()?)
    });
    from_edges.or_else(|| {
        // A `tclIndex` stands in its library directory, a `pkgIndex.tcl` there
        // or one below.
        let libraries: Vec<&str> = nodes
            .iter()
            .filter(|node| node["kind"] == "index")
            .filter_map(|node| Path::new(node["path"].as_str()?).parent())
            .flat_map(|dir| [Some(dir), dir.parent()])
            .filter_map(|dir| dir?.to_str())
            .filter(|dir| !dir.is_empty())
            .collect();
        nodes
            .iter()
            .filter_map(|node| node["text"].as_str())
            .flat_map(str::split_whitespace)
            .map(bare)
            .find_map(|word| libraries.iter().find_map(|dir| root_of(&word, dir)))
    })
}

/// `relative` under `root`, or an error when it is absolute or climbs out.
fn inside(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    let safe = !relative.is_empty()
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if safe {
        Ok(root.join(path))
    } else {
        Err(format!(
            "refusing to write outside the workspace: {relative}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_round_trip_through_utf16() {
        let text = "set a 1\nputs \u{1F600}x\n";
        let at_x = lsp_position(text, 2, 7);
        assert_eq!(at_x, Position::new(1, 7));
        assert_eq!(line_column(text, at_x), (2, 7));
        assert_eq!(lsp_position(text, 1, 99), Position::new(0, 7));
    }

    #[test]
    fn a_script_shows_where_the_workspace_stood() {
        let root = |edges: Value, text: &str| {
            recorded_root(&json!({
                "loadTree": {
                    "nodes": [
                        { "kind": "workspace", "path": "main.tcl", "text": text },
                        { "kind": "workspace", "path": "lib/a.tcl", "text": "" },
                        { "kind": "index", "path": "pkgs/x/pkgIndex.tcl", "text": "" },
                    ],
                    "edges": edges,
                },
            }))
        };
        let ws = Some(PathBuf::from("/abs/ws"));
        for written in ["/abs/ws/lib/a.tcl", "{/abs/ws/lib/a.tcl}"] {
            assert_eq!(root(json!([{ "to": 1, "written": written }]), ""), ws);
        }
        assert_eq!(root(json!([{ "to": 1, "written": "lib/a.tcl" }]), ""), None);
        for (dir, shown) in [
            ("/abs/ws/pkgs", &ws),
            ("/abs/ws/pkgs/x", &ws),
            ("/abs/lib", &None),
        ] {
            let script = format!("lappend auto_path {{{dir}}}\n");
            assert_eq!(&root(json!([]), &script), shown, "{dir}");
        }
    }

    #[test]
    fn a_replay_never_writes_outside_its_workspace() {
        let root = Path::new("/tmp/replay");
        assert!(inside(root, "lib/a.tcl").is_ok());
        assert!(inside(root, "../a.tcl").is_err());
        assert!(inside(root, "/etc/passwd").is_err());
        assert!(inside(root, "~/x").is_ok_and(|p| p.starts_with(root)));
        assert!(inside(root, "").is_err());
    }
}
