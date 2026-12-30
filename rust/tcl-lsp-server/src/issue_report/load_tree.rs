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

//! Every file the analysis read for one document, and why.
//!
//! A depth-first walk in source order from the named file, so the order is
//! the order Tcl would reach them. Each file's edges come from its own
//! analysis, and each edge is resolved with the resolver the server itself
//! uses: `resolve_source_edge` for `source`, the package database
//! for `package require`, `auto_load` and `namespace import`, and the
//! workspace index for a command a closed or open file defines. Workspace
//! files are walked; library files, binaries and spec packs are leaves.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use serde_json::{Value, json};
use tcl_binding::signature_scan::types::PackageRequireOrigin;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_diagnostics::auto_path_eval::{
    FoldedPathConstants, OriginalSourcePathExpression, PathConstantAssignments,
    capture_load_target_path_expression, capture_source_target_path_expression,
};
use tcl_ide_workspace::package_index::{PackageInfo, PackageOrigin};
use tcl_ide_workspace::package_resolver::PackagePrefer;
use tcl_syntax::naming::{
    authored_namespace_hint_tail, is_absolute, key_holder_and_tail, qualifier_segments,
    root_unrooted_key,
};
use tower_lsp_server::jsonrpc;
use tower_lsp_server::ls_types::Uri;

use tcl_binding::project_paths::lexically_normalise;
use tcl_lsp_session::document_path::DocumentPath as _;

use crate::Backend;

/// The most nodes a tree records; the walk stops there and says so.
const NODE_CAP: usize = 1_000;

/// Why an edge's target was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unresolved {
    DynamicPath,
    PackageNotFound,
    VersionConflict,
    OutsideWorkspace,
    FileNotFound,
    NamespaceNotFound,
}

impl Unresolved {
    const fn word(self) -> &'static str {
        match self {
            Self::DynamicPath => "dynamicPath",
            Self::PackageNotFound => "packageNotFound",
            Self::VersionConflict => "versionConflict",
            Self::OutsideWorkspace => "outsideWorkspace",
            Self::FileNotFound => "fileNotFound",
            Self::NamespaceNotFound => "namespaceNotFound",
        }
    }
}

/// An edge found in one file, resolved when the walk reaches it.
#[derive(Debug, Clone)]
enum Pending {
    Source {
        raw_path: String,
        is_literal: bool,
        expression: Option<Box<OriginalSourcePathExpression>>,
    },
    Load {
        raw_path: String,
        is_literal: bool,
        expression: Option<Box<OriginalSourcePathExpression>>,
    },
    Require(Require),
    Import {
        pattern: String,
        namespace: String,
    },
    AutoLoad {
        command: String,
        files: Vec<PathBuf>,
    },
    Defined {
        command: String,
        uri: String,
    },
}

/// A `package require` as the walk resolves it.
#[derive(Debug, Clone)]
struct Require {
    name: String,
    requirements: Vec<String>,
    exact: bool,
    prefer: PackagePrefer,
}

#[derive(Debug, Clone)]
struct Site {
    offset: u32,
    /// The word as the source writes it.
    written: String,
    pending: Pending,
}

/// A file on the walk's stack: its id and the edges still to resolve.
struct Frame {
    node: usize,
    uri: String,
    text: Arc<str>,
    constants: PathConstantAssignments,
    /// Constants the workspace's load order carries into this file.
    imported: FoldedPathConstants,
    dialect: String,
    sites: std::vec::IntoIter<Site>,
}

/// The walk as one edge sees it: the nodes on the stack, and the files the
/// edge newly reads.
struct Reach<'s> {
    on_stack: &'s [usize],
    read: Vec<(usize, ReadFile)>,
}

impl Reach<'_> {
    /// How an edge to `node`, already loaded, reaches it again.
    fn repeat(&self, node: usize) -> &'static str {
        if self.on_stack.contains(&node) {
            "cycle"
        } else {
            "repeat"
        }
    }
}

/// What the report knows about one file.
struct ReadFile {
    uri: String,
    text: Arc<str>,
    dialect: String,
    analysis: Arc<AnalysisResult>,
}

pub(super) struct Walker<'a> {
    backend: &'a Backend,
    root: PathBuf,
    home: Option<PathBuf>,
    /// The root with its symlinks followed: what a file's real path must
    /// lie under to be read.
    real_root: PathBuf,
    include_libraries: bool,
    /// The most nodes the tree records: [`NODE_CAP`].
    cap: usize,
    nodes: Vec<Value>,
    edges: Vec<Value>,
    visited: HashMap<PathBuf, usize>,
    /// How the script spelt each file it named outside the workspace.
    outside_names: HashMap<PathBuf, String>,
    /// The workspace's `pkgIndex.tcl` and `tclIndex` files a
    /// resolution read, by path.
    indexes: HashMap<PathBuf, usize>,
    /// Namespaces each workspace node defines a proc in.
    namespaces: Vec<(usize, HashSet<String>)>,
    /// Every live workspace proc's qualified name and defining document, the
    /// first in URI order where several define one.
    workspace_procs: HashMap<String, String>,
    truncated: bool,
}

impl<'a> Walker<'a> {
    pub(super) async fn new(backend: &'a Backend, root: PathBuf, include_libraries: bool) -> Self {
        let workspace_procs = {
            let index = backend.session.workspace.workspace_index.read().await;
            let mut procs: Vec<(String, String)> = index
                .live_procs()
                .map(|p| (absolute(&p.qualified_name), p.uri.clone()))
                .collect();
            procs.sort();
            let mut map = HashMap::new();
            for (name, uri) in procs {
                map.entry(name).or_insert(uri);
            }
            map
        };
        let root = lexically_normalise(&root);
        let store = Arc::clone(&backend.session.store);
        let probe = root.clone();
        let real_root = crate::rt::spawn_blocking(move || store.canonical_source_path(&probe))
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| root.clone());
        Self {
            backend,
            root,
            home: super::redact::home_dir(),
            real_root,
            include_libraries,
            cap: NODE_CAP,
            nodes: Vec::new(),
            edges: Vec::new(),
            visited: HashMap::new(),
            outside_names: HashMap::new(),
            indexes: HashMap::new(),
            namespaces: Vec::new(),
            workspace_procs,
            truncated: false,
        }
    }

    /// Walk from the named file, whose `text` and `dialect` are what the
    /// report records for it (the minimised source when there is one).
    pub(super) async fn walk(
        mut self,
        uri: &Uri,
        text: Arc<str>,
        dialect: String,
    ) -> jsonrpc::Result<Value> {
        let Some(path) = uri.document_path().map(|path| lexically_normalise(&path)) else {
            return Ok(json!({ "nodes": [], "edges": [], "truncated": false }));
        };
        let analysis = self
            .backend
            .fresh_analysis_for(uri, Arc::clone(&text), dialect.clone())
            .await?;
        let first = ReadFile {
            uri: uri.as_str().to_owned(),
            text,
            dialect,
            analysis,
        };
        let node = self.add_workspace_node(&path, &first);
        let mut stack = vec![self.frame(node, first).await];
        while !self.truncated {
            let Some(frame) = stack.last_mut() else {
                break;
            };
            let Some(site) = frame.sites.next() else {
                stack.pop();
                continue;
            };
            let reached = self.resolve(&stack, &site).await;
            // Pushed last-first, so the first file an edge reached is walked
            // first and the order stays the order Tcl would reach them.
            for (node, file) in reached.into_iter().rev() {
                let frame = self.frame(node, file).await;
                stack.push(frame);
            }
        }
        Ok(json!({
            "nodes": self.nodes,
            "edges": self.edges,
            "truncated": self.truncated,
        }))
    }

    async fn frame(&mut self, node: usize, file: ReadFile) -> Frame {
        let defined: HashSet<String> = file
            .analysis
            .all_procs
            .keys()
            .map(|name| key_holder_and_tail(&absolute(name)).0.to_owned())
            .collect();
        self.namespaces.push((node, defined));
        let sites = self.sites(&file).await;
        let imported = self
            .backend
            .session
            .workspace
            .workspace_index
            .read()
            .await
            .imported_path_constants_for(&file.uri);
        Frame {
            node,
            imported,
            uri: file.uri,
            text: file.text,
            constants: file.analysis.path_constant_assignments.clone(),
            dialect: file.dialect,
            sites: sites.into_iter(),
        }
    }

    /// Every edge one file's analysis records, in source order.
    async fn sites(&self, file: &ReadFile) -> Vec<Site> {
        let analysis = &file.analysis;
        let mut sites = Vec::new();
        for source in &analysis.source_targets {
            sites.push(Site {
                offset: source.range.start(),
                written: source.raw_path.clone(),
                pending: Pending::Source {
                    raw_path: source.raw_path.clone(),
                    is_literal: source.is_literal,
                    expression: capture_source_target_path_expression(analysis, source)
                        .map(Box::new),
                },
            });
        }
        let default_prefer = self.backend.default_package_prefer().await;
        for require in &analysis.package_requires {
            if require.origin != PackageRequireOrigin::Source {
                continue;
            }
            sites.push(Site {
                offset: require.range.start(),
                written: require.name.clone(),
                pending: Pending::Require(Require {
                    name: require.name.clone(),
                    requirements: require.requirements.clone(),
                    exact: require.exact,
                    prefer: tcl_ide_workspace::package_index::package_prefer_at(
                        analysis,
                        require.range.start(),
                        default_prefer,
                    ),
                }),
            });
        }
        for load in &analysis.load_targets {
            sites.push(Site {
                offset: load.range.start(),
                written: load.raw_path.clone(),
                pending: Pending::Load {
                    raw_path: load.raw_path.clone(),
                    is_literal: load.is_literal,
                    expression: capture_load_target_path_expression(analysis, load).map(Box::new),
                },
            });
        }
        for import in &analysis.namespace_imports {
            if import.conjectured {
                continue;
            }
            sites.push(Site {
                offset: import.range.start(),
                written: file
                    .text
                    .get(import.range.start() as usize..import.range.end() as usize)
                    .unwrap_or(&import.pattern)
                    .to_owned(),
                pending: Pending::Import {
                    pattern: import.pattern.clone(),
                    namespace: import.ns.clone(),
                },
            });
        }
        sites.extend(self.command_sites(file).await);
        sites.sort_by_key(|site| site.offset);
        sites
    }

    /// The commands this file calls that a library's `tclIndex` or another
    /// workspace file defines: one edge per command or file, at its first
    /// call.
    async fn command_sites(&self, file: &ReadFile) -> Vec<Site> {
        let registry =
            crate::registry_for_dialect(&self.backend.session.packs, &file.dialect).await;
        if let Ok(uri) = Uri::from_str(&file.uri) {
            self.backend
                .fold_open_document_auto_paths(&uri, &file.analysis)
                .await;
        }
        let resolver = self.backend.session.workspace.package_resolver.read().await;
        let mut auto_loaded: HashSet<&str> = HashSet::new();
        let mut defined_in: HashSet<&str> = HashSet::new();
        let mut sites = Vec::new();
        for call in &file.analysis.command_invocations {
            if call.resolved_user_definition || call.indirect || call.callback_arity.is_some() {
                continue;
            }
            let namespace = call
                .resolution_candidates
                .first()
                .map(|candidate| key_holder_and_tail(candidate).0)
                .filter(|holder| !holder.is_empty())
                .unwrap_or("::");
            let files = resolver.resolve_auto_command(&call.name, namespace);
            // A command the interpreter defines itself is never auto-loaded.
            let builtin = registry
                .specs(&call.name)
                .iter()
                .any(|spec| spec.required_package.is_none());
            if !files.is_empty() && !builtin {
                if auto_loaded.insert(call.name.as_str()) {
                    sites.push(Site {
                        offset: call.range.start(),
                        written: call.name.clone(),
                        pending: Pending::AutoLoad {
                            command: call.name.clone(),
                            files,
                        },
                    });
                }
                continue;
            }
            let Some(uri) = call
                .resolution_candidates
                .iter()
                .find_map(|candidate| self.workspace_procs.get(&absolute(candidate)))
            else {
                continue;
            };
            if uri != &file.uri && defined_in.insert(uri.as_str()) {
                sites.push(Site {
                    offset: call.range.start(),
                    written: call.name.clone(),
                    pending: Pending::Defined {
                        command: call.name.clone(),
                        uri: uri.clone(),
                    },
                });
            }
        }
        sites
    }

    /// Resolve one edge of the file on top of `stack`, record it, and return
    /// the files it newly reads.
    async fn resolve(&mut self, stack: &[Frame], site: &Site) -> Vec<(usize, ReadFile)> {
        let Some(parent) = stack.last() else {
            return Vec::new();
        };
        let on_stack: Vec<usize> = stack.iter().map(|f| f.node).collect();
        let mut reach = Reach {
            on_stack: &on_stack,
            read: Vec::new(),
        };
        let (line, column) = line_column(&parent.text, site.offset);
        let base = json!({
            "from": parent.node,
            "site": { "path": parent.uri, "line": line, "column": column },
            "written": site.written,
        });
        match &site.pending {
            Pending::Source {
                raw_path,
                is_literal,
                expression,
            }
            | Pending::Load {
                raw_path,
                is_literal,
                expression,
            } => {
                // A binary is listed, never read, but its path resolves as
                // a `source` path does.
                let binary = matches!(site.pending, Pending::Load { .. });
                let cause = if binary { "load" } else { "source" };
                let edge = with(&base, json!({ "cause": cause }));
                let target = tcl_lsp_workspace::source_graph::resolve_source_edge(
                    &parent.uri,
                    raw_path,
                    expression.as_deref(),
                    site.offset,
                    &parent.constants,
                    &parent.imported,
                );
                match target {
                    Some(uri) if binary => self.list_binary(edge, &uri).await,
                    Some(uri) => self.reach_workspace_file(edge, &uri, &mut reach).await,
                    None if *is_literal => self.unresolved(&edge, Unresolved::FileNotFound, None),
                    None => self.unresolved(&edge, Unresolved::DynamicPath, None),
                }
            }
            Pending::Require(request) => {
                let edge = with(&base, json!({ "cause": "packageRequire" }));
                self.require(edge, request, &parent.dialect, &mut reach)
                    .await;
            }
            Pending::Import { pattern, namespace } => {
                let edge = with(
                    &base,
                    json!({ "cause": "namespaceImport", "pattern": pattern }),
                );
                self.import(edge, pattern, namespace, &mut reach).await;
            }
            Pending::AutoLoad { command, files } => {
                for file in files {
                    let edge = with(&base, json!({ "cause": "autoLoad", "command": command }));
                    self.reach_indexed_path(edge, file, &mut reach).await;
                }
            }
            Pending::Defined { command, uri } => {
                self.defined(&base, command, uri, &mut reach).await;
            }
        }
        reach.read
    }

    /// Follow a call to the file the workspace scan or an open editor says
    /// defines the command, unless something has already read that file.
    async fn defined(&mut self, base: &Value, command: &str, uri: &str, reach: &mut Reach<'_>) {
        let Some(path) = Uri::from_str(uri)
            .ok()
            .and_then(|u| u.document_path().map(|path| lexically_normalise(&path)))
        else {
            return;
        };
        // Reached already, by a `source` or an earlier call: the edge that
        // read it says why.
        if self.visited.contains_key(&path) {
            return;
        }
        let open = {
            let docs = self.backend.session.documents.lock("issue_report").await;
            Uri::from_str(uri).is_ok_and(|u| docs.contains_key(&u))
        };
        let cause = if open {
            "openDocument"
        } else {
            "workspaceScan"
        };
        let edge = with(base, json!({ "cause": cause, "command": command }));
        self.reach_workspace_file(edge, uri, reach).await;
    }

    async fn require(
        &mut self,
        edge: Value,
        request: &Require,
        dialect: &str,
        reach: &mut Reach<'_>,
    ) {
        let Require {
            name,
            requirements,
            exact,
            prefer,
        } = request;
        let requested = requirements.join(" ");
        let chosen: Option<PackageInfo> = {
            let resolver = self.backend.session.workspace.package_resolver.read().await;
            resolver
                .select_provider(
                    name,
                    requirements.first().map(String::as_str),
                    *exact,
                    *prefer,
                )
                .cloned()
        };
        let package = |version: Option<&str>, resolution: &str| {
            json!({
                "name": name,
                "requested": (!requested.is_empty()).then_some(requested.as_str()),
                "exact": exact,
                "version": version,
                "resolution": resolution,
            })
        };
        if let Some(info) = chosen {
            let library_root = self.library_root(&info);
            // A module is its own declaration; any other index file the
            // workspace holds is read to resolve the package, so it is part
            // of the tree.
            if library_root.is_none() && info.origin() != PackageOrigin::Module {
                self.index_node(&info.pkg_index_path).await;
            }
            let mut described = package(Some(&info.version), info.origin().word());
            described["declaredBy"] = json!(match &library_root {
                Some(root) => relative_to(&info.pkg_index_path, root),
                None => info.pkg_index_path.display().to_string(),
            });
            let edge = with(&edge, json!({ "package": described }));
            if info.source_files.is_empty() {
                self.record(with(
                    &edge,
                    json!({ "to": null, "outcome": "listed", "detail": "binary extension: no Tcl source to read" }),
                ));
                return;
            }
            for file in &info.source_files {
                match &library_root {
                    None => self.reach_path(edge.clone(), file, reach).await,
                    Some(root) => self.reach_library(&edge, file, &info, root, reach),
                }
            }
            return;
        }
        let (offered, declared_by): (Vec<String>, Vec<PathBuf>) = {
            let resolver = self.backend.session.workspace.package_resolver.read().await;
            resolver
                .declarations(name)
                .iter()
                .map(|info| (info.version.clone(), info.pkg_index_path.clone()))
                .unzip()
        };
        if !offered.is_empty() {
            // The workspace files declaring the versions on offer, so a
            // replay offers the same ones.
            for path in &declared_by {
                self.index_node(path).await;
            }
            let edge = with(&edge, json!({ "package": package(None, "none") }));
            let detail = format!("available: {}", offered.join(", "));
            self.unresolved(&edge, Unresolved::VersionConflict, Some(&detail));
            return;
        }
        if let Some(provided) = self.provided_without_file(name, dialect).await {
            let mut fields = json!({
                "package": package(provided.version.as_deref(), provided.resolution),
                "to": null,
                "outcome": "provided",
            });
            if let Some(pack) = provided.pack {
                fields["pack"] = pack;
            }
            self.record(with(&edge, fields));
        } else {
            let edge = with(&edge, json!({ "package": package(None, "none") }));
            self.unresolved(&edge, Unresolved::PackageNotFound, None);
        }
    }

    /// A package a program can require with no file to read: the
    /// interpreter's own, one a spec pack describes, or one the registry
    /// knows.
    async fn provided_without_file(&self, name: &str, dialect: &str) -> Option<Provided> {
        // The interpreter's own package (`Tcl`) needs no search.
        let core = tcl_registry::model::resolve_known_environment(dialect)
            .and_then(|resolved| resolved.definition.core)
            .filter(|core| {
                tcl_dialect::model::DialectPoint::tcl_version_of_release(core.default_release)
                    .is_some_and(|version| {
                        version.core_provided_packages().iter().any(|package| {
                            package.role == tcl_dialect::CorePackageRole::InterpreterRelease
                                && package.name == name
                        })
                    })
            });
        if let Some(core) = core {
            return Some(Provided {
                version: Some(core.default_release.to_string()),
                resolution: "interpreter",
                pack: None,
            });
        }
        let packs = self.backend.spec_packs().await;
        if let Some(pack) = packs.packs.iter().find(|pack| {
            pack.ambient_packages.iter().any(|row| row.name == name)
                || pack
                    .commands
                    .iter()
                    .any(|command| command.spec.required_package == Some(name))
        }) {
            return Some(Provided {
                version: pack
                    .ambient_packages
                    .iter()
                    .find(|row| row.name == name)
                    .map(|row| row.version.to_owned()),
                resolution: "specPack",
                pack: Some(
                    json!({ "name": pack.name, "tier": pack.tier.label(), "dslVersion": pack.dsl_version }),
                ),
            });
        }
        let registry = crate::registry_for_dialect(&self.backend.session.packs, dialect).await;
        if registry.is_ambient_package(name) {
            Some(Provided {
                version: registry.ambient_package_floor(name).map(str::to_owned),
                resolution: "interpreter",
                pack: None,
            })
        } else {
            registry.provides_package(name).then_some(Provided {
                version: None,
                resolution: "bundled",
                pack: None,
            })
        }
    }

    async fn import(&mut self, edge: Value, pattern: &str, namespace: &str, reach: &mut Reach<'_>) {
        let imported: Vec<(String, Vec<PathBuf>)> = {
            let resolver = self.backend.session.workspace.package_resolver.read().await;
            resolver
                .resolve_auto_import(pattern, namespace)
                .into_iter()
                .map(|(command, files)| (command.to_owned(), files.to_vec()))
                .collect()
        };
        if !imported.is_empty() {
            for (command, files) in imported {
                for file in files {
                    let edge = with(&edge, json!({ "command": command }));
                    self.reach_indexed_path(edge, &file, reach).await;
                }
            }
            return;
        }
        let wanted = key_holder_and_tail(&absolute(pattern)).0.to_owned();
        if let Some((node, _)) = self
            .namespaces
            .iter()
            .find(|(_, defined)| defined.contains(&wanted))
        {
            let node = *node;
            self.already_loaded(&edge, node, reach.repeat(node));
            return;
        }
        let defined = self
            .workspace_procs
            .iter()
            .filter(|(name, _)| {
                key_holder_and_tail(name).0 == wanted
                    || authored_namespace_hint_tail(name, &wanted).is_some()
            })
            .map(|(_, uri)| uri.clone())
            .min();
        match defined {
            Some(uri) => self.reach_workspace_file(edge, &uri, reach).await,
            None => self.unresolved(&edge, Unresolved::NamespaceNotFound, None),
        }
    }

    /// The `tclIndex` that makes `file` auto-loadable, recorded as a node
    /// when the workspace holds it.
    async fn tcl_index(&mut self, file: &Path) -> Option<PathBuf> {
        let index = self
            .backend
            .session
            .workspace
            .package_resolver
            .read()
            .await
            .tcl_index_for(file)
            .map(Path::to_path_buf)?;
        self.index_node(&index).await;
        Some(index)
    }

    /// Record a workspace index file a resolution read, once.
    async fn index_node(&mut self, path: &Path) {
        let path = lexically_normalise(path);
        if self.indexes.contains_key(&path) || self.outside(&path).await || !self.admit() {
            return;
        }
        let store = Arc::clone(&self.backend.session.store);
        let read_path = path.clone();
        let Some((text, _)) = crate::rt::spawn_blocking(move || store.read_source(&read_path))
            .await
            .ok()
            .and_then(Result::ok)
        else {
            return;
        };
        let node = self.nodes.len();
        self.nodes.push(json!({
            "id": node,
            "kind": "index",
            "path": path.display().to_string(),
            "sha256": crate::sha256_hex(text.as_bytes()),
            "text": text,
        }));
        self.indexes.insert(path, node);
    }

    /// The directory a library package's paths are shown relative to — the
    /// `auto_path` entry it was found under — or `None` for a package inside
    /// the workspace.
    fn library_root(&self, info: &PackageInfo) -> Option<PathBuf> {
        if lexically_normalise(&info.pkg_index_path).starts_with(&self.root) {
            return None;
        }
        let levels = match info.origin() {
            PackageOrigin::Module => qualifier_segments(info.name.as_bytes()).len(),
            PackageOrigin::PkgIndex => 2,
        };
        info.pkg_index_path
            .ancestors()
            .nth(levels)
            .map(Path::to_path_buf)
    }

    /// Follow an edge to `uri`, a document URI the workspace may hold.
    async fn reach_workspace_file(&mut self, edge: Value, uri: &str, reach: &mut Reach<'_>) {
        match Uri::from_str(uri)
            .ok()
            .and_then(|u| u.document_path().map(std::borrow::Cow::into_owned))
        {
            Some(path) => self.reach_path(edge, &path, reach).await,
            None => self.unresolved(&edge, Unresolved::FileNotFound, None),
        }
    }

    /// Spell `path`, outside the workspace, so a replay from another root
    /// names the same file: relative to an external autoload index's
    /// directory, as the script wrote it where any edge wrote it absolutely, and
    /// otherwise relative to the workspace root.
    fn outside_target(&mut self, edge: &mut Value, path: &Path, index: Option<&Path>) {
        if let Some(base) = index
            .filter(|index| !index.starts_with(&self.root))
            .and_then(Path::parent)
            && let Some(relative) = relative_path(path, base)
        {
            edge["target"] = json!(relative);
            edge["targetBase"] = json!("tclIndex");
        } else if edge["written"]
            .as_str()
            .map(Path::new)
            .is_some_and(|written| written.is_absolute() && lexically_normalise(written) == path)
        {
            edge["target"] = edge["written"].clone();
            edge["targetBase"] = json!("written");
            if let Some(written) = edge["written"].as_str() {
                self.outside_names
                    .insert(path.to_path_buf(), written.to_owned());
            }
        } else if let Some(written) = self.outside_names.get(path) {
            edge["target"] = json!(written);
            edge["targetBase"] = json!("written");
        } else {
            edge["target"] = json!(relative_to(path, &self.root));
        }
    }

    /// Follow an autoload edge and retain the resolver's index path as its basis.
    async fn reach_indexed_path(&mut self, mut edge: Value, path: &Path, reach: &mut Reach<'_>) {
        let index = self.tcl_index(path).await.map(|p| lexically_normalise(&p));
        edge["tclIndex"] = json!(index.as_deref().map(|path| {
            super::redact::autoload_index_path(path, &self.root, self.home.as_deref())
        }));
        self.reach_path_with_index(edge, path, index.as_deref(), reach)
            .await;
    }

    async fn reach_path(&mut self, edge: Value, path: &Path, reach: &mut Reach<'_>) {
        self.reach_path_with_index(edge, path, None, reach).await;
    }

    /// Follow an edge to `path`: already loaded, outside the workspace,
    /// missing, or read now.
    async fn reach_path_with_index(
        &mut self,
        mut edge: Value,
        path: &Path,
        index: Option<&Path>,
        reach: &mut Reach<'_>,
    ) {
        let path = lexically_normalise(path);
        if let Some(&node) = self.visited.get(&path) {
            self.already_loaded(&edge, node, reach.repeat(node));
            return;
        }
        if !self.admit() {
            return;
        }
        if self.outside(&path).await {
            self.outside_target(&mut edge, &path, index);
            self.unresolved(&edge, Unresolved::OutsideWorkspace, None);
            return;
        }
        let Some(file) = self.read(&path).await else {
            let edge = with(&edge, json!({ "target": relative_to(&path, &self.root) }));
            self.unresolved(&edge, Unresolved::FileNotFound, None);
            return;
        };
        let node = self.add_workspace_node(&path, &file);
        self.record(with(&edge, json!({ "to": node, "outcome": "read" })));
        reach.read.push((node, file));
    }

    /// Follow an edge into a library: listed with its version and hash, its
    /// text only when asked for, and never walked.
    fn reach_library(
        &mut self,
        edge: &Value,
        file: &Path,
        info: &PackageInfo,
        root: &Path,
        reach: &Reach<'_>,
    ) {
        if let Some(&node) = self.visited.get(file) {
            self.already_loaded(edge, node, reach.repeat(node));
            return;
        }
        if !self.admit() {
            return;
        }
        let Ok((text, _)) = self.backend.session.store.read_source(file) else {
            let edge = with(edge, json!({ "target": relative_to(file, root) }));
            self.unresolved(&edge, Unresolved::FileNotFound, None);
            return;
        };
        let node = self.nodes.len();
        let mut entry = json!({
            "id": node,
            "kind": "library",
            "path": relative_to(file, root),
            "library": info.name,
            "version": info.version,
            "sha256": crate::sha256_hex(text.as_bytes()),
        });
        if self.include_libraries {
            entry["text"] = json!(text);
        }
        self.nodes.push(entry);
        self.visited.insert(file.to_path_buf(), node);
        self.record(with(edge, json!({ "to": node, "outcome": "read" })));
    }

    /// List a binary `load` names: never read, hashed when it is there.
    async fn list_binary(&mut self, mut edge: Value, uri: &str) {
        let Some(path) = Uri::from_str(uri)
            .ok()
            .and_then(|u| u.document_path().map(|path| lexically_normalise(&path)))
        else {
            self.unresolved(&edge, Unresolved::FileNotFound, None);
            return;
        };
        if let Some(&node) = self.visited.get(&path) {
            self.already_loaded(&edge, node, "repeat");
            return;
        }
        if !self.admit() {
            return;
        }
        if self.outside(&path).await {
            self.outside_target(&mut edge, &path, None);
            self.unresolved(&edge, Unresolved::OutsideWorkspace, None);
            return;
        }
        let store = Arc::clone(&self.backend.session.store);
        let read_path = path.clone();
        let bytes = crate::rt::spawn_blocking(move || store.read(&read_path))
            .await
            .ok()
            .and_then(Result::ok);
        let Some(bytes) = bytes else {
            let edge = with(&edge, json!({ "target": relative_to(&path, &self.root) }));
            self.unresolved(&edge, Unresolved::FileNotFound, None);
            return;
        };
        let node = self.nodes.len();
        self.nodes.push(json!({
            "id": node,
            "kind": "binary",
            "path": path.display().to_string(),
            "sha256": crate::sha256_hex(&bytes),
        }));
        self.visited.insert(path, node);
        self.record(with(&edge, json!({ "to": node, "outcome": "listed" })));
    }

    /// A workspace file's text, dialect and analysis: the editor's buffer
    /// when it is open, the disk otherwise, with the dialect the workspace
    /// scan gave it.
    async fn read(&self, path: &Path) -> Option<ReadFile> {
        let uri = crate::canonical_file_uri(path)?;
        let open = {
            let docs = self.backend.session.documents.lock("issue_report").await;
            docs.contains_key(&uri)
        };
        let doc = self.backend.read_document(&uri).await.ok()??;
        let dialect = if open {
            doc.dialect.clone()
        } else {
            self.backend.dialect_for_closed(&uri, &doc.text).await
        };
        let analysis = self
            .backend
            .analysis_for(&uri, Arc::clone(&doc.text), dialect.clone())
            .await
            .ok()?;
        Some(ReadFile {
            uri: uri.as_str().to_owned(),
            text: doc.text,
            dialect,
            analysis,
        })
    }

    fn add_workspace_node(&mut self, path: &Path, file: &ReadFile) -> usize {
        let node = self.nodes.len();
        self.nodes.push(json!({
            "id": node,
            "kind": "workspace",
            "path": path.display().to_string(),
            "dialect": file.dialect,
            "sha256": crate::sha256_hex(file.text.as_bytes()),
            "text": &*file.text,
        }));
        self.visited.insert(path.to_path_buf(), node);
        node
    }

    /// Whether `path`, already folded, lies outside the workspace: by its
    /// `..` steps, or on the disk through a symlink. A path the store cannot
    /// resolve is left to the read, where only an open editor buffer can
    /// supply it.
    async fn outside(&self, path: &Path) -> bool {
        if !path.starts_with(&self.root) {
            return true;
        }
        let store = Arc::clone(&self.backend.session.store);
        let probe = path.to_path_buf();
        crate::rt::spawn_blocking(move || store.canonical_source_path(&probe))
            .await
            .ok()
            .flatten()
            .is_some_and(|real| !real.starts_with(&self.real_root))
    }

    /// Whether the tree may hold one more node. At the cap it is truncated
    /// and the walk stops: no further file is read.
    fn admit(&mut self) -> bool {
        if self.nodes.len() >= self.cap {
            self.truncated = true;
        }
        !self.truncated
    }

    fn already_loaded(&mut self, edge: &Value, node: usize, repeat: &str) {
        self.record(with(
            edge,
            json!({ "to": node, "outcome": "alreadyLoaded", "repeat": repeat }),
        ));
    }

    fn unresolved(&mut self, edge: &Value, reason: Unresolved, detail: Option<&str>) {
        let mut edge = with(
            edge,
            json!({ "to": null, "outcome": "unresolved", "reason": reason.word() }),
        );
        if let Some(detail) = detail {
            edge["detail"] = json!(detail);
        }
        self.record(edge);
    }

    fn record(&mut self, edge: Value) {
        self.edges.push(edge);
    }
}

/// A package satisfied without a file: the version it offers, how, and the
/// spec pack that describes it.
struct Provided {
    version: Option<String>,
    resolution: &'static str,
    pack: Option<Value>,
}

/// `base` with `extra`'s fields added.
fn with(base: &Value, extra: Value) -> Value {
    let mut out = base.clone();
    if let (Some(out), Value::Object(extra)) = (out.as_object_mut(), extra) {
        out.extend(extra);
    }
    out
}

fn absolute(name: &str) -> String {
    if is_absolute(name) {
        name.to_owned()
    } else {
        root_unrooted_key(name)
    }
}

/// `path` relative to `root` with `/` separators, climbing out of `root`
/// with `..` when it must; as written only when the two share no prefix (a
/// different drive).
fn relative_to(path: &Path, root: &Path) -> String {
    relative_path(path, root).unwrap_or_else(|| path.display().to_string())
}

fn relative_path(path: &Path, root: &Path) -> Option<String> {
    let parts: Vec<_> = path.components().collect();
    let base: Vec<_> = root.components().collect();
    let common = parts.iter().zip(&base).take_while(|(a, b)| a == b).count();
    (common > 0).then(|| {
        std::iter::repeat_n("..".into(), base.len() - common)
            .chain(
                parts[common..]
                    .iter()
                    .map(|c| c.as_os_str().to_string_lossy()),
            )
            .collect::<Vec<std::borrow::Cow<'_, str>>>()
            .join("/")
    })
}

/// The 1-based line and column (in characters) of byte `offset` in `text`.
pub(super) fn line_column(text: &str, offset: u32) -> (usize, usize) {
    let offset = (offset as usize).min(text.len());
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let column = before[line_start..].chars().count() + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_walk_reads_no_file_past_its_cap() {
        use std::fmt::Write as _;

        crate::tests::install_surfaces();
        let root =
            std::env::temp_dir().join(format!("tcl-lsp-load-tree-cap-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let mut main = String::new();
        for i in 0..5 {
            std::fs::write(root.join(format!("f{i}.tcl")), format!("set v{i} {i}\n")).unwrap();
            writeln!(
                main,
                "source [file join [file dirname [info script]] f{i}.tcl]"
            )
            .unwrap();
        }
        let uri = crate::canonical_file_uri(root.join("main.tcl")).unwrap();
        let backend = crate::tests::test_backend();
        let mut walker = Walker::new(&backend, root.clone(), false).await;
        walker.cap = 3;
        let tree = walker
            .walk(&uri, Arc::from(main.as_str()), "tcl8.6".to_owned())
            .await
            .unwrap();
        std::fs::remove_dir_all(&root).ok();

        assert_eq!(tree["truncated"], true);
        assert_eq!(tree["nodes"].as_array().map(Vec::len), Some(3));
        let outcomes: Vec<&Value> = tree["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| &e["outcome"])
            .collect();
        assert_eq!(outcomes, ["read", "read"]);
    }

    #[test]
    fn line_column_is_one_based_and_counts_characters() {
        let text = "set a 1\nputs \u{e9}x\n";
        assert_eq!(line_column(text, 0), (1, 1));
        assert_eq!(line_column(text, 8), (2, 1));
        let x = u32::try_from(text.find('x').unwrap()).unwrap();
        assert_eq!(line_column(text, x), (2, 7));
    }

    #[test]
    fn relative_paths_use_forward_slashes() {
        let root = Path::new("/lib/tcllib1.21");
        assert_eq!(
            relative_to(Path::new("/lib/tcllib1.21/json/json.tcl"), root),
            "json/json.tcl"
        );
        assert_eq!(relative_to(Path::new("/lib/x.tcl"), root), "../x.tcl");
        assert_eq!(
            relative_to(Path::new("/elsewhere/x.tcl"), root),
            "../../elsewhere/x.tcl"
        );
    }
}
