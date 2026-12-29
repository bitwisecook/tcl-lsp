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

//! `tcl-lsp.generateIssueReport`: one file that says what the server did with
//! one document, ready to paste into an issue.
//!
//! [`Backend::generate_issue_report_command`] is the only place a bundle is
//! built. `tcl report` hosts this server in-process ([`local`]) and calls the
//! same command, so the editor and the terminal use the same bundle schema.
//! The schema is in
//! `docs/design/contracts/issue-report.md`.
//!
//! What goes in is deliberately narrow: the named file and the workspace
//! files its load tree reads, never the rest of the workspace; library files
//! by path, version and hash; paths made workspace-relative; no environment
//! variables and no credentials.

mod index;
mod load_tree;
mod markdown;
mod redact;

#[cfg(not(target_family = "wasm"))]
pub mod local;

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use serde_json::{Value, json};
use tower_lsp_server::LanguageServer;
use tower_lsp_server::jsonrpc;
use tower_lsp_server::ls_types::{
    CodeLensParams, GotoDefinitionParams, GotoDefinitionResponse, HoverParams, PartialResultParams,
    Position, ReferenceContext, ReferenceParams, TextDocumentIdentifier,
    TextDocumentPositionParams, Uri, WorkDoneProgressParams,
};

pub use markdown::bundle_from_markdown;

use crate::Backend;
use crate::dialect_choice::SettingSources;
use redact::{Redactor, canonical};
use tcl_lsp_core::vfs::lexically_normalise;

/// The workspace command every surface calls.
pub const COMMAND: &str = "tcl-lsp.generateIssueReport";

/// The bundle's schema version. A field that changes meaning bumps it.
pub const SCHEMA: u64 = 1;

/// The privacy statement every surface shows next to the command.
pub const PRIVACY_NOTICE: &str = "The report contains the source of the named file and of every \
     workspace file its load tree reads, but no other workspace file. Library files are listed \
     by path, version and hash unless you ask for their text. Paths are made relative to the \
     workspace (your home directory becomes ~), and no environment variables or credentials \
     are included. Review it before posting.";

/// Keys of `getEffectiveConfig` the bundle leaves out: the URIs it was asked
/// about, and what the environment section already says.
const EFFECTIVE_CONFIG_OMITTED: &[&str] = &[
    "uri",
    "folder_uri",
    "known_folder_uris",
    "dialect",
    "dialect_id",
    "dialect_display_name",
    "dialect_short_name",
    "dialect_kind",
    "dialect_description",
    "dialect_provenance",
    "dialect_explicitly_set",
    "session_dialect_override",
    "spec_packs_loaded",
    "pack_file_extensions",
];

/// What a caller asked to be reported.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ReportRequest {
    uri: Uri,
    /// The LSP position (0-based, UTF-16) for references, definition and hover.
    position: Option<Position>,
    /// The diagnostic code to minimise the named file for.
    minimize: Option<String>,
    include_libraries: bool,
}

impl ReportRequest {
    /// Arguments are one object: `{uri, position?, minimize?, includeLibraries?}`.
    fn from_args(args: &[Value]) -> Option<Self> {
        let options = args.first()?.as_object()?;
        Some(Self {
            uri: Uri::from_str(options.get("uri")?.as_str()?).ok()?,
            position: options
                .get("position")
                .and_then(|p| serde_json::from_value(p.clone()).ok()),
            minimize: options
                .get("minimize")
                .and_then(Value::as_str)
                .filter(|code| !code.is_empty())
                .map(str::to_owned),
            include_libraries: options
                .get("includeLibraries")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    }
}

impl Backend {
    pub(super) async fn issue_report_command(
        &self,
        args: &[Value],
    ) -> jsonrpc::Result<Option<Value>> {
        let report = self.generate_issue_report_command(args).await?;
        #[cfg(not(target_family = "wasm"))]
        if crate::editor_index_actions::enabled_argument(args, "open") {
            let markdown = report
                .as_ref()
                .and_then(|report| report["markdown"].as_str())
                .ok_or_else(|| jsonrpc::Error::invalid_params("No reportable Tcl document."))?;
            self.show_index_document("tcl-issue-report.md", markdown.to_owned())
                .await?;
        }
        Ok(report)
    }

    /// Handle `tcl-lsp.generateIssueReport`: `{markdown, bundle, notice}` for
    /// the named document or folder, or null when it cannot be read. `notice`
    /// is [`PRIVACY_NOTICE`], for an editor to show beside the report.
    pub(crate) async fn generate_issue_report_command(
        &self,
        args: &[Value],
    ) -> jsonrpc::Result<Option<Value>> {
        let Some(request) = ReportRequest::from_args(args) else {
            return Ok(None);
        };
        self.wait_for_workspace_scan().await;
        let index = self.report_index(&request.uri).await;
        let root = self.report_root(&request.uri).await;
        let settings = self.report_settings(&request.uri, &root).await;
        let (environment, load_tree, minimized, outputs) =
            match self.read_document(&request.uri).await {
                Some(doc) => self.report_document(&request, &doc, &root).await?,
                // A folder: the environment and settings its files would
                // get, and nothing to walk.
                None if request
                    .uri
                    .to_file_path()
                    .is_some_and(|path| self.store.is_dir(&path)) =>
                {
                    let environment = self.report_environment(&request.uri, "tcl", "", None).await;
                    let tree = json!({ "nodes": [], "edges": [], "truncated": false });
                    (environment, tree, None, json!({}))
                }
                None => return Ok(None),
            };

        let mut bundle = canonical(json!({
            "schema": SCHEMA,
            "generatedAt": generated_at(),
            "tclLsp": {
                "version": tcl_version::VERSION,
                "commit": tcl_version::COMMIT,
                "profile": tcl_version::PROFILE,
            },
            "request": {
                "file": request.uri.as_str(),
                "position": request.position,
                "minimize": request.minimize,
                "includeLibraries": request.include_libraries,
            },
            "environment": environment,
            "settings": settings,
            "index": index,
            "loadTree": load_tree,
            "minimized": minimized.map(|mut m| {
                if let Some(m) = m.as_object_mut() {
                    m.remove("source");
                }
                m
            }),
            "outputs": outputs,
        }));
        let store = Arc::clone(&self.store);
        let bundle = crate::rt::spawn_blocking(move || {
            Redactor::new(&root, redact::home_dir().as_deref(), &*store).bundle(&mut bundle);
            bundle
        })
        .await
        .map_err(|_| jsonrpc::Error::internal_error())?;
        let markdown = markdown::render(&bundle);
        Ok(Some(
            json!({ "markdown": markdown, "bundle": bundle, "notice": PRIVACY_NOTICE }),
        ))
    }

    /// The environment, load tree, minimisation and outputs for an open or
    /// on-disk document.
    async fn report_document(
        &self,
        request: &ReportRequest,
        doc: &crate::DocumentState,
        root: &Path,
    ) -> jsonrpc::Result<(Value, Value, Option<Value>, Value)> {
        let minimized = match &request.minimize {
            Some(code) => {
                self.minimize_diagnostic_command(&[json!(request.uri.as_str()), json!(code)])
                    .await?
            }
            None => None,
        };
        let reduced: Option<Arc<str>> = minimized
            .as_ref()
            .and_then(|m| m.get("source"))
            .and_then(Value::as_str)
            .map(Arc::from);
        let text = reduced.clone().unwrap_or_else(|| Arc::clone(&doc.text));
        let environment = self
            .report_environment(
                &request.uri,
                &doc.language_id,
                &doc.text,
                Some(&doc.dialect),
            )
            .await;
        let load_tree = load_tree::Walker::new(self, root.to_path_buf(), request.include_libraries)
            .await
            .walk(&request.uri, Arc::clone(&text), doc.dialect.clone())
            .await;
        let outputs = self
            .report_outputs(request, doc, reduced.is_some(), text, root)
            .await;
        Ok((environment, load_tree, minimized, outputs))
    }

    /// The directory paths are made relative to: the deepest workspace folder
    /// holding the document, else the document's own directory.
    async fn report_root(&self, uri: &Uri) -> PathBuf {
        let folders = self.workspace_folder_urls().await;
        crate::deepest_folder_containing(uri, &folders)
            .and_then(|folder| Uri::from_str(&folder).ok())
            .and_then(|folder| folder.to_file_path().map(std::borrow::Cow::into_owned))
            .or_else(|| {
                uri.to_file_path()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
            })
            .unwrap_or_default()
    }

    /// The dialect and how it was picked, the environment it names, and the
    /// libraries the package database searches.
    ///
    /// `in_use` is the dialect the document was analysed under, when there
    /// is a document.
    async fn report_environment(
        &self,
        uri: &Uri,
        language_id: &str,
        text: &str,
        in_use: Option<&str>,
    ) -> Value {
        let (dialect, in_use) = self.report_dialect(uri, language_id, text, in_use).await;
        let environment = tcl_registry::model::resolve_known_environment(&in_use).map(|resolved| {
            let definition = &*resolved.definition;
            json!({
                "id": definition.id.as_str(),
                "displayName": definition.display_name.as_ref(),
                "kind": definition.kind.word(),
                "provenance": definition.provenance.word(),
            })
        });
        let (auto_path, installations) = self.report_tcl_installations().await;
        json!({
            "dialect": dialect,
            "environment": environment,
            "autoPath": auto_path,
            "tclInstallations": installations,
            "specPacks": self.report_spec_packs().await,
        })
    }

    /// How the dialect was picked, and the dialect the document was analysed
    /// under.
    async fn report_dialect(
        &self,
        uri: &Uri,
        language_id: &str,
        text: &str,
        in_use: Option<&str>,
    ) -> (Value, String) {
        let document_override = self.document_dialect_override(uri).await;
        let folder_dialects = self.folder_dialect_overrides().await;
        let session = self.session_dialect().await;
        let choice = Self::dialect_choice_for_open_sync(
            uri,
            language_id,
            text,
            document_override.as_deref(),
            &folder_dialects,
            &session,
        );
        let layers = self.resolved_policy_layers(uri).await;
        let session_override = self.session_dialect_override.lock().await.clone();
        let folder_from_initialisation = {
            let named = self.folder_dialects.lock().await;
            let folders: Vec<Uri> = folder_dialects.iter().map(|(f, _)| f.clone()).collect();
            crate::deepest_folder_containing(uri, &folders)
                .is_some_and(|deepest| named.iter().any(|(f, _)| f.as_str() == deepest))
        };
        let dialect_key = |layer: &Value| {
            layer
                .get("dialect")
                .and_then(Value::as_str)
                .filter(|d| !d.trim().is_empty())
                .map(str::to_owned)
        };
        let (project_ini, editor, user_ini) = (
            dialect_key(&layers.project),
            dialect_key(&layers.editor),
            dialect_key(&layers.global),
        );
        let choice = choice.settle(&SettingSources {
            session_override: session_override.as_deref(),
            folder_from_initialisation,
            project_ini: project_ini.as_deref(),
            editor: editor.as_deref(),
            user_ini: user_ini.as_deref(),
            explicit: *self.default_dialect_explicit.lock().await,
        });
        let mut dialect = choice.to_json();
        dialect["languageId"] = json!(language_id);
        // The document was analysed under the dialect it holds; a resolution
        // run now that disagrees (a setting changed since) is worth seeing.
        let in_use = in_use.unwrap_or(&choice.dialect);
        if choice.dialect != in_use {
            dialect["inUse"] = json!(in_use);
        }
        (dialect, in_use.to_owned())
    }

    /// The library search path, less what `TCLLIBPATH` adds, and the Tcl
    /// installations found.
    async fn report_tcl_installations(&self) -> (Vec<Value>, Vec<Value>) {
        let installs = self.list_tcl_installations_command().await;
        // `TCLLIBPATH` is an environment variable, so the directories it adds
        // stay out of the report.
        let from_env: Vec<String> = tcl_lsp_core::tcl_install::tcllibpath_dirs()
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let auto_path = installs
            .get("activeAutoPath")
            .and_then(Value::as_array)
            .map_or_default(|dirs| {
                dirs.iter()
                    .filter(|d| d.as_str().is_none_or(|d| !from_env.iter().any(|e| e == d)))
                    .cloned()
                    .collect()
            });
        let installations = installs
            .get("installations")
            .and_then(Value::as_array)
            .map_or_default(|all| {
                all.iter()
                    .map(|i| json!({ "version": i.get("version"), "tclLibrary": i.get("tclLibrary") }))
                    .collect()
            });
        (auto_path, installations)
    }

    /// The spec packs loaded.
    async fn report_spec_packs(&self) -> Vec<Value> {
        let (_, mut spec_packs, _) = self.spec_pack_report().await;
        // A bundled or user pack's directory is the install's or the
        // user's, not the workspace's: its file names say which pack it is.
        for pack in &mut spec_packs {
            if pack["tier"] == "bundled" || pack["tier"] == "user" {
                let names: Vec<Value> = pack["files"].as_array().map_or_default(|files| {
                    files
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|f| {
                            json!(
                                Path::new(f)
                                    .file_name()
                                    .map_or(f.into(), |n| n.to_string_lossy())
                            )
                        })
                        .collect()
                });
                pack["files"] = json!(names);
            }
        }
        spec_packs
    }

    /// The settings in effect for the document, and the configuration files
    /// they came from.
    ///
    /// Effective values rather than the editor's raw settings: an editor
    /// sends every default it knows, so its raw layer would make the same
    /// configuration read differently from each surface.
    async fn report_settings(&self, uri: &Uri, root: &Path) -> Value {
        let mut effective = self
            .get_effective_config_command(&[json!(uri.as_str())])
            .await
            .ok()
            .flatten()
            .unwrap_or(Value::Null);
        if let Some(map) = effective.as_object_mut() {
            for key in EFFECTIVE_CONFIG_OMITTED {
                map.remove(*key);
            }
        }
        let store = Arc::clone(&self.store);
        let project = tcl_lsp_core::tcl_install::project_config_path(root);
        let user = tcl_lsp_core::tcl_install::user_config_path();
        let files = crate::rt::spawn_blocking(move || {
            let mut files = Vec::new();
            if let Ok(text) = store.read_to_string(&project) {
                files.push(json!({
                    "layer": "project",
                    "path": project.display().to_string(),
                    "ini": redact::ini(&text),
                }));
            }
            // The user's file is named by its layer alone: where it lives is
            // a fact about the reporter's machine, not about the bug.
            if let Some(Ok(text)) = user.map(|path| store.read_to_string(&path)) {
                files.push(json!({ "layer": "user", "ini": redact::ini(&text) }));
            }
            files
        })
        .await
        .unwrap_or_default();
        json!({ "effective": effective, "files": files })
    }

    /// The raw LSP answers for the document: diagnostics and code lenses, and
    /// at the position references, definition and hover. A minimised report
    /// has only the diagnostics of the minimised source. A hover that
    /// describes a definition outside the workspace is left out, because it
    /// quotes a file the report does not carry.
    async fn report_outputs(
        &self,
        request: &ReportRequest,
        doc: &crate::DocumentState,
        minimized: bool,
        text: Arc<str>,
        root: &Path,
    ) -> Value {
        let uri = &request.uri;
        let mut diagnostics = self
            .full_diagnostics_for(uri, text, doc.dialect.clone(), &doc.language_id)
            .await;
        diagnostics.sort_by(|a, b| {
            (a.range.start, a.range.end, &a.message).cmp(&(b.range.start, b.range.end, &b.message))
        });
        if minimized {
            return json!({ "diagnostics": diagnostics });
        }

        let document = TextDocumentIdentifier { uri: uri.clone() };
        let lenses = <Self as LanguageServer>::code_lens(
            self,
            CodeLensParams {
                text_document: document.clone(),
                work_done_progress_params: WorkDoneProgressParams::default(),
                partial_result_params: PartialResultParams::default(),
            },
        )
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        let mut code_lenses = Vec::with_capacity(lenses.len());
        for lens in lenses {
            let resolved = <Self as LanguageServer>::code_lens_resolve(self, lens.clone())
                .await
                .unwrap_or(lens);
            code_lenses.push(json!({
                "range": resolved.range,
                "title": resolved.command.as_ref().map(|c| c.title.as_str()),
                "command": resolved.command.as_ref().map(|c| c.command.as_str()),
            }));
        }

        let mut outputs = json!({ "diagnostics": diagnostics, "codeLenses": code_lenses });
        let Some(position) = request.position else {
            return outputs;
        };
        let at = TextDocumentPositionParams {
            text_document: document,
            position,
        };
        let mut references = <Self as LanguageServer>::references(
            self,
            ReferenceParams {
                text_document_position: at.clone(),
                work_done_progress_params: WorkDoneProgressParams::default(),
                partial_result_params: PartialResultParams::default(),
                context: ReferenceContext {
                    include_declaration: true,
                },
            },
        )
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        references
            .sort_by(|a, b| (a.uri.as_str(), a.range.start).cmp(&(b.uri.as_str(), b.range.start)));
        let definition = <Self as LanguageServer>::goto_definition(
            self,
            GotoDefinitionParams {
                text_document_position_params: at.clone(),
                work_done_progress_params: WorkDoneProgressParams::default(),
                partial_result_params: PartialResultParams::default(),
            },
        )
        .await
        .ok()
        .flatten();
        let hover = <Self as LanguageServer>::hover(
            self,
            HoverParams {
                text_document_position_params: at,
                work_done_progress_params: WorkDoneProgressParams::default(),
            },
        )
        .await
        .ok()
        .flatten();
        let quotes_outside = match &definition {
            Some(answer) if hover.is_some() => {
                self.any_outside(definition_uris(answer), root).await
            }
            _ => false,
        };
        outputs["references"] = json!(references);
        outputs["definition"] = json!(definition);
        outputs["hover"] = if quotes_outside {
            json!({ "omitted": "outsideWorkspace" })
        } else {
            json!(hover)
        };
        outputs
    }

    /// Whether any of `uris` names a file outside the workspace at `root`,
    /// links followed.
    async fn any_outside(&self, uris: Vec<Uri>, root: &Path) -> bool {
        let store = Arc::clone(&self.store);
        let root = root.to_path_buf();
        crate::rt::spawn_blocking(move || {
            let root = lexically_normalise(&root);
            let real_root = store.canonicalize(&root).unwrap_or_else(|_| root.clone());
            uris.iter().filter_map(Uri::to_file_path).any(|path| {
                store.canonicalize(&path).map_or_else(
                    // An unsaved buffer.
                    |_| !lexically_normalise(&path).starts_with(&root),
                    |real| !real.starts_with(&real_root),
                )
            })
        })
        .await
        .unwrap_or(true)
    }
}

/// The files a definition answer names.
fn definition_uris(answer: &GotoDefinitionResponse) -> Vec<Uri> {
    match answer {
        GotoDefinitionResponse::Scalar(location) => vec![location.uri.clone()],
        GotoDefinitionResponse::Array(locations) => {
            locations.iter().map(|l| l.uri.clone()).collect()
        }
        GotoDefinitionResponse::Link(links) => links.iter().map(|l| l.target_uri.clone()).collect(),
    }
}

/// `bundle` without the fields that differ between two runs of the same
/// report: when it was made, how long the source was before a minimisation
/// (a replay starts from the minimised source), and the hash of a binary the
/// report lists but does not carry. Index observations describe the original
/// session's cache, which a fresh replay cannot reproduce.
#[must_use]
pub fn replay_view(bundle: &Value) -> Value {
    let mut view = bundle.clone();
    if let Some(map) = view.as_object_mut() {
        map.remove("generatedAt");
        map.remove("index");
    }
    if let Some(nodes) = view
        .get_mut("loadTree")
        .and_then(|tree| tree.get_mut("nodes"))
        .and_then(Value::as_array_mut)
    {
        for node in nodes.iter_mut().filter(|node| node["kind"] == "binary") {
            if let Some(node) = node.as_object_mut() {
                node.remove("sha256");
            }
        }
    }
    if let Some(minimized) = view.get_mut("minimized").and_then(Value::as_object_mut) {
        minimized.remove("originalLines");
    }
    view
}

/// The [`replay_view`]s of a report and of its replay, without what the
/// replay cannot reach.
///
/// A report names a file outside the workspace but does not carry it, so the
/// replay finds the file only where the script's path still leads to it.
/// Where it does not, the edge, and the answers about a definition in such a
/// file, say nothing about the server and are left out of both views.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplayViews {
    /// The report's view.
    pub recorded: Value,
    /// The replay's view.
    pub replayed: Value,
    /// The words that led outside in the report and nowhere in the replay.
    pub unreachable: Vec<String>,
}

impl ReplayViews {
    /// The views of `recorded` and of `replayed`.
    #[must_use]
    pub fn new(recorded: &Value, replayed: &Value) -> Self {
        let mut views = Self {
            recorded: replay_view(recorded),
            replayed: replay_view(replayed),
            unreachable: Vec::new(),
        };
        let same_site = |a: &Value, b: &Value| {
            ["from", "cause", "written", "site"]
                .iter()
                .all(|key| a[key] == b[key])
        };
        let lost: Vec<Value> = {
            let found = edges_of(&views.replayed);
            edges_of(&views.recorded)
                .iter()
                .filter(|edge| edge["reason"] == "outsideWorkspace")
                .filter(|edge| {
                    found
                        .iter()
                        .find(|other| same_site(edge, other))
                        .is_none_or(|other| other["reason"] == "fileNotFound")
                })
                .cloned()
                .collect()
        };
        if lost.is_empty() {
            return views;
        }
        for view in [&mut views.recorded, &mut views.replayed] {
            if let Some(edges) = view["loadTree"]["edges"].as_array_mut() {
                edges.retain(|edge| !lost.iter().any(|other| same_site(edge, other)));
            }
        }
        if defined_in_uncarried_file(&views.recorded) {
            for view in [&mut views.recorded, &mut views.replayed] {
                if let Some(outputs) = view["outputs"].as_object_mut() {
                    outputs.retain(|key, _| {
                        !matches!(key.as_str(), "references" | "definition" | "hover")
                    });
                }
            }
        }
        views.unreachable = lost
            .iter()
            .filter_map(|edge| edge["written"].as_str().map(str::to_owned))
            .collect();
        views.unreachable.dedup();
        views
    }
}

fn edges_of(bundle: &Value) -> &[Value] {
    bundle["loadTree"]["edges"]
        .as_array()
        .map_or(&[], Vec::as_slice)
}

/// Whether the definition a report gives is in a file it does not carry. The
/// references and the hover describe that definition too.
fn defined_in_uncarried_file(bundle: &Value) -> bool {
    let nodes = bundle["loadTree"]["nodes"].as_array();
    let is_carried = |uri: &str| {
        nodes
            .into_iter()
            .flatten()
            .any(|node| node["path"] == uri && node["text"].is_string())
    };
    let definition = &bundle["outputs"]["definition"];
    definition
        .as_array()
        .map_or(std::slice::from_ref(definition), Vec::as_slice)
        .iter()
        .flat_map(|location| [&location["uri"], &location["targetUri"]])
        .filter_map(Value::as_str)
        .any(|uri| !is_carried(uri))
}

/// Now, as an RFC 3339 UTC timestamp to the second; null where the host has
/// no clock (the browser worker).
fn generated_at() -> Value {
    if cfg!(all(target_family = "wasm", target_os = "unknown")) {
        return Value::Null;
    }
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    json!(rfc3339(seconds))
}

/// `seconds` since the Unix epoch as `YYYY-MM-DDTHH:MM:SSZ`.
fn rfc3339(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let rem = seconds % 86_400;
    // Howard Hinnant's days-from-civil, inverted.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_formats_known_instants() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_796_386_215), "2026-12-04T12:10:15Z");
    }

    #[test]
    fn the_request_is_one_object() {
        let request = ReportRequest::from_args(&[json!({
            "uri": "file:///w/main.tcl",
            "position": { "line": 2, "character": 4 },
            "minimize": "W100",
            "includeLibraries": true,
        })])
        .expect("parses");
        assert_eq!(request.position, Some(Position::new(2, 4)));
        assert_eq!(request.minimize.as_deref(), Some("W100"));
        assert!(request.include_libraries);
        assert!(ReportRequest::from_args(&[json!("file:///w/main.tcl")]).is_none());
        let bare =
            ReportRequest::from_args(&[json!({ "uri": "file:///w/main.tcl", "minimize": "" })])
                .expect("parses");
        assert_eq!(bare.minimize, None);
    }

    #[test]
    fn a_replay_ignores_session_observations() {
        let bundle = json!({
            "generatedAt": "x",
            "index": { "lastScan": { "restored": 4 } },
            "minimized": { "originalLines": 9, "reducedLines": 2 },
        });
        assert_eq!(
            replay_view(&bundle),
            json!({ "minimized": { "reducedLines": 2 } })
        );
    }

    #[test]
    fn a_replay_ignores_the_bytes_of_a_binary_it_could_not_carry() {
        let bundle = json!({ "loadTree": { "nodes": [
            { "kind": "binary", "path": "bin/x.so", "sha256": "ab" },
            { "kind": "workspace", "path": "main.tcl", "sha256": "cd" },
        ] } });
        assert_eq!(
            replay_view(&bundle),
            json!({ "loadTree": { "nodes": [
                { "kind": "binary", "path": "bin/x.so" },
                { "kind": "workspace", "path": "main.tcl", "sha256": "cd" },
            ] } })
        );
    }
}
