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
//! uses: [`crate::resolve_source_edge`] for `source`, the package database
//! for `package require`, `auto_load` and `namespace import`, and the
//! workspace index for a command a closed or open file defines. Workspace
//! files are walked; library files, binaries and spec packs are leaves.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use serde_json::{Value, json};
use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::auto_path_eval::PathConstantWrite;
use tcl_compiler::signature_scan::types::PackageRequireOrigin;
use tcl_lsp_core::package_resolver::{PackageInfo, PackageOrigin, PackagePrefer};
use tower_lsp_server::ls_types::Uri;

use crate::Backend;

/// The most files a tree records; a walk that reaches it says so.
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
    },
    Require {
        name: String,
        requirements: Vec<String>,
        exact: bool,
        prefer: PackagePrefer,
    },
    Load {
        raw_path: String,
        is_literal: bool,
    },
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
    constants: Vec<PathConstantWrite>,
    dialect: String,
    sites: std::vec::IntoIter<Site>,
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
    include_libraries: bool,
    nodes: Vec<Value>,
    edges: Vec<Value>,
    visited: HashMap<PathBuf, usize>,
    /// The workspace's `pkgIndex.tcl`, `tclIndex` and `tclpkg.tcl` files a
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
            let index = backend.workspace_index.read().await;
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
        Self {
            backend,
            root,
            include_libraries,
            nodes: Vec::new(),
            edges: Vec::new(),
            visited: HashMap::new(),
            indexes: HashMap::new(),
            namespaces: Vec::new(),
            workspace_procs,
            truncated: false,
        }
    }

    /// Walk from the named file, whose `text` and `dialect` are what the
    /// report records for it (the minimised source when there is one).
    pub(super) async fn walk(mut self, uri: &Uri, text: Arc<str>, dialect: String) -> Value {
        let Some(path) = uri.to_file_path().map(std::borrow::Cow::into_owned) else {
            return json!({ "nodes": [], "edges": [], "truncated": false });
        };
        let analysis = self
            .backend
            .fresh_analysis_for(uri, Arc::clone(&text), dialect.clone())
            .await;
        let first = ReadFile {
            uri: uri.as_str().to_owned(),
            text,
            dialect,
            analysis,
        };
        let node = self.add_workspace_node(&path, &first);
        let mut stack = vec![self.frame(node, first).await];
        while let Some(frame) = stack.last_mut() {
            let Some(site) = frame.sites.next() else {
                stack.pop();
                continue;
            };
            let from = frame.node;
            let parent_uri = frame.uri.clone();
            let parent_text = Arc::clone(&frame.text);
            let constants = frame.constants.clone();
            let dialect = frame.dialect.clone();
            let on_stack: Vec<usize> = stack.iter().map(|f| f.node).collect();
            let reached = self
                .resolve(
                    from,
                    &parent_uri,
                    &parent_text,
                    &constants,
                    &dialect,
                    &site,
                    &on_stack,
                )
                .await;
            // Pushed last-first, so the first file an edge reached is walked
            // first and the order stays the order Tcl would reach them.
            for (node, file) in reached.into_iter().rev() {
                if self.nodes.len() >= NODE_CAP {
                    self.truncated = true;
                    break;
                }
                let frame = self.frame(node, file).await;
                stack.push(frame);
            }
        }
        json!({
            "nodes": self.nodes,
            "edges": self.edges,
            "truncated": self.truncated,
        })
    }

    async fn frame(&mut self, node: usize, file: ReadFile) -> Frame {
        let defined: HashSet<String> = file
            .analysis
            .all_procs
            .keys()
            .filter_map(|name| {
                absolute(name)
                    .rsplit_once("::")
                    .map(|(ns, _)| ns.to_owned())
            })
            .collect();
        self.namespaces.push((node, defined));
        let sites = self.sites(&file).await;
        Frame {
            node,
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
                pending: Pending::Require {
                    name: require.name.clone(),
                    requirements: require.requirements.clone(),
                    exact: require.exact,
                    prefer: tcl_lsp_core::package_resolver::package_prefer_at(
                        analysis,
                        require.range.start(),
                        default_prefer,
                    ),
                },
            });
        }
        for load in &analysis.load_targets {
            sites.push(Site {
                offset: load.range.start(),
                written: load.raw_path.clone(),
                pending: Pending::Load {
                    raw_path: load.raw_path.clone(),
                    is_literal: load.is_literal,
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
        let registry = self.backend.registry_for_dialect(&file.dialect).await;
        let resolver = self.backend.package_resolver.read().await;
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
                .and_then(|candidate| candidate.rsplit_once("::"))
                .map_or("::", |(ns, _)| if ns.is_empty() { "::" } else { ns });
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

    /// Resolve one edge, record it, and return the files it newly reads.
    #[allow(clippy::too_many_arguments)]
    async fn resolve(
        &mut self,
        from: usize,
        parent_uri: &str,
        parent_text: &str,
        constants: &[PathConstantWrite],
        dialect: &str,
        site: &Site,
        on_stack: &[usize],
    ) -> Vec<(usize, ReadFile)> {
        let (line, column) = line_column(parent_text, site.offset);
        let base = json!({
            "from": from,
            "site": { "path": parent_uri, "line": line, "column": column },
            "written": site.written,
        });
        let mut reached = Vec::new();
        match &site.pending {
            Pending::Source {
                raw_path,
                is_literal,
            }
            | Pending::Load {
                raw_path,
                is_literal,
            } => {
                // A binary is listed, never read, but its path resolves as
                // a `source` path does.
                let binary = matches!(site.pending, Pending::Load { .. });
                let cause = if binary { "load" } else { "source" };
                let edge = with(&base, json!({ "cause": cause }));
                let target = crate::resolve_source_edge(
                    parent_uri,
                    raw_path,
                    *is_literal,
                    constants,
                    &HashMap::new(),
                );
                match target {
                    Some(uri) if binary => self.list_binary(edge, &uri).await,
                    Some(uri) => {
                        self.reach_workspace_file(edge, &uri, on_stack, &mut reached)
                            .await;
                    }
                    None if *is_literal => self.unresolved(&edge, Unresolved::FileNotFound, None),
                    None => self.unresolved(&edge, Unresolved::DynamicPath, None),
                }
            }
            Pending::Require {
                name,
                requirements,
                exact,
                prefer,
            } => {
                let edge = with(&base, json!({ "cause": "packageRequire" }));
                self.require(
                    edge,
                    name,
                    requirements,
                    *exact,
                    *prefer,
                    dialect,
                    on_stack,
                    &mut reached,
                )
                .await;
            }
            Pending::Import { pattern, namespace } => {
                let edge = with(
                    &base,
                    json!({ "cause": "namespaceImport", "pattern": pattern }),
                );
                self.import(edge, pattern, namespace, on_stack, &mut reached)
                    .await;
            }
            Pending::AutoLoad { command, files } => {
                for file in files {
                    let index = self.tcl_index(file).await;
                    let edge = with(
                        &base,
                        json!({
                            "cause": "autoLoad",
                            "command": command,
                            "tclIndex": index.map(|p| p.display().to_string()),
                        }),
                    );
                    self.reach_path(edge, file, on_stack, &mut reached).await;
                }
            }
            Pending::Defined { command, uri } => {
                self.defined(&base, command, uri, on_stack, &mut reached)
                    .await;
            }
        }
        reached
    }

    /// Follow a call to the file the workspace scan or an open editor says
    /// defines the command, unless something has already read that file.
    async fn defined(
        &mut self,
        base: &Value,
        command: &str,
        uri: &str,
        on_stack: &[usize],
        reached: &mut Vec<(usize, ReadFile)>,
    ) {
        let Some(path) = Uri::from_str(uri)
            .ok()
            .and_then(|u| u.to_file_path().map(std::borrow::Cow::into_owned))
        else {
            return;
        };
        // Reached already, by a `source` or an earlier call: the edge that
        // read it says why.
        if self.visited.contains_key(&path) {
            return;
        }
        let open = {
            let docs = self.backend.documents.lock("issue_report").await;
            Uri::from_str(uri).is_ok_and(|u| docs.contains_key(&u))
        };
        let cause = if open {
            "openDocument"
        } else {
            "workspaceScan"
        };
        let edge = with(base, json!({ "cause": cause, "command": command }));
        self.reach_workspace_file(edge, uri, on_stack, reached)
            .await;
    }

    #[allow(clippy::too_many_arguments)]
    async fn require(
        &mut self,
        edge: Value,
        name: &str,
        requirements: &[String],
        exact: bool,
        prefer: PackagePrefer,
        dialect: &str,
        on_stack: &[usize],
        reached: &mut Vec<(usize, ReadFile)>,
    ) {
        let requested = requirements.join(" ");
        let chosen: Option<PackageInfo> = {
            let resolver = self.backend.package_resolver.read().await;
            resolver
                .select_provider(
                    name,
                    requirements.first().map(String::as_str),
                    exact,
                    prefer,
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
            if library_root.is_none() && info.origin != PackageOrigin::Module {
                self.index_node(&info.pkg_index_path).await;
            }
            let mut described = package(Some(&info.version), info.origin.word());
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
                    None => self.reach_path(edge.clone(), file, on_stack, reached).await,
                    Some(root) => {
                        self.reach_library(&edge, file, &info, root, on_stack);
                    }
                }
            }
            return;
        }
        let (offered, declared_by): (Vec<String>, Vec<PathBuf>) = {
            let resolver = self.backend.package_resolver.read().await;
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
            .filter(|core| core.family.core_package() == Some(name));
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
        let registry = self.backend.registry_for_dialect(dialect).await;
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

    async fn import(
        &mut self,
        edge: Value,
        pattern: &str,
        namespace: &str,
        on_stack: &[usize],
        reached: &mut Vec<(usize, ReadFile)>,
    ) {
        let imported: Vec<(String, Vec<PathBuf>)> = {
            let resolver = self.backend.package_resolver.read().await;
            resolver
                .resolve_auto_import(pattern, namespace)
                .into_iter()
                .map(|(command, files)| (command.to_owned(), files.to_vec()))
                .collect()
        };
        if !imported.is_empty() {
            for (command, files) in imported {
                for file in files {
                    let index = self.tcl_index(&file).await;
                    let edge = with(
                        &edge,
                        json!({
                            "command": command,
                            "tclIndex": index.map(|p| p.display().to_string()),
                        }),
                    );
                    self.reach_path(edge, &file, on_stack, reached).await;
                }
            }
            return;
        }
        let wanted = absolute(pattern)
            .rsplit_once("::")
            .map_or_default(|(ns, _)| ns.to_owned());
        if let Some((node, _)) = self
            .namespaces
            .iter()
            .find(|(_, defined)| defined.contains(&wanted))
        {
            let node = *node;
            let repeat = if on_stack.contains(&node) {
                "cycle"
            } else {
                "repeat"
            };
            self.record(with(
                &edge,
                json!({ "to": node, "outcome": "alreadyLoaded", "repeat": repeat }),
            ));
            return;
        }
        let prefix = format!("{wanted}::");
        let defined = self
            .workspace_procs
            .iter()
            .filter(|(name, _)| name.starts_with(&prefix))
            .map(|(_, uri)| uri.clone())
            .min();
        match defined {
            Some(uri) => {
                self.reach_workspace_file(edge, &uri, on_stack, reached)
                    .await;
            }
            None => self.unresolved(&edge, Unresolved::NamespaceNotFound, None),
        }
    }

    /// The `tclIndex` that makes `file` auto-loadable, recorded as a node
    /// when the workspace holds it.
    async fn tcl_index(&mut self, file: &Path) -> Option<PathBuf> {
        let index = self
            .backend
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
        if !path.starts_with(&self.root) || self.indexes.contains_key(path) {
            return;
        }
        let store = std::sync::Arc::clone(&self.backend.store);
        let read_path = path.to_path_buf();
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
        self.indexes.insert(path.to_path_buf(), node);
    }

    /// The directory a library package's paths are shown relative to — the
    /// `auto_path` entry it was found under — or `None` for a package inside
    /// the workspace.
    fn library_root(&self, info: &PackageInfo) -> Option<PathBuf> {
        if info.pkg_index_path.starts_with(&self.root) {
            return None;
        }
        let levels = match info.origin {
            PackageOrigin::Module => 1 + info.name.matches("::").count(),
            PackageOrigin::PkgIndex | PackageOrigin::Manifest => 2,
        };
        info.pkg_index_path
            .ancestors()
            .nth(levels)
            .map(Path::to_path_buf)
    }

    /// Follow an edge to `uri`, a document URI the workspace may hold.
    async fn reach_workspace_file(
        &mut self,
        edge: Value,
        uri: &str,
        on_stack: &[usize],
        reached: &mut Vec<(usize, ReadFile)>,
    ) {
        match Uri::from_str(uri)
            .ok()
            .and_then(|u| u.to_file_path().map(std::borrow::Cow::into_owned))
        {
            Some(path) => self.reach_path(edge, &path, on_stack, reached).await,
            None => self.unresolved(&edge, Unresolved::FileNotFound, None),
        }
    }

    /// Follow an edge to `path`: already loaded, outside the workspace,
    /// missing, or read now.
    async fn reach_path(
        &mut self,
        edge: Value,
        path: &Path,
        on_stack: &[usize],
        reached: &mut Vec<(usize, ReadFile)>,
    ) {
        if let Some(&node) = self.visited.get(path) {
            let repeat = if on_stack.contains(&node) {
                "cycle"
            } else {
                "repeat"
            };
            self.record(with(
                &edge,
                json!({ "to": node, "outcome": "alreadyLoaded", "repeat": repeat }),
            ));
            return;
        }
        if !path.starts_with(&self.root) {
            let edge = with(&edge, json!({ "target": relative_to(path, &self.root) }));
            self.unresolved(&edge, Unresolved::OutsideWorkspace, None);
            return;
        }
        let Some(file) = self.read(path).await else {
            let edge = with(&edge, json!({ "target": relative_to(path, &self.root) }));
            self.unresolved(&edge, Unresolved::FileNotFound, None);
            return;
        };
        let node = self.add_workspace_node(path, &file);
        self.record(with(&edge, json!({ "to": node, "outcome": "read" })));
        reached.push((node, file));
    }

    /// Follow an edge into a library: listed with its version and hash, its
    /// text only when asked for, and never walked.
    fn reach_library(
        &mut self,
        edge: &Value,
        file: &Path,
        info: &PackageInfo,
        root: &Path,
        on_stack: &[usize],
    ) {
        if let Some(&node) = self.visited.get(file) {
            let repeat = if on_stack.contains(&node) {
                "cycle"
            } else {
                "repeat"
            };
            self.record(with(
                edge,
                json!({ "to": node, "outcome": "alreadyLoaded", "repeat": repeat }),
            ));
            return;
        }
        let Ok((text, _)) = self.backend.store.read_source(file) else {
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
    async fn list_binary(&mut self, edge: Value, uri: &str) {
        let Some(path) = Uri::from_str(uri)
            .ok()
            .and_then(|u| u.to_file_path().map(std::borrow::Cow::into_owned))
        else {
            self.unresolved(&edge, Unresolved::FileNotFound, None);
            return;
        };
        if let Some(&node) = self.visited.get(&path) {
            self.record(with(
                &edge,
                json!({ "to": node, "outcome": "alreadyLoaded", "repeat": "repeat" }),
            ));
            return;
        }
        if !path.starts_with(&self.root) {
            let edge = with(&edge, json!({ "target": relative_to(&path, &self.root) }));
            self.unresolved(&edge, Unresolved::OutsideWorkspace, None);
            return;
        }
        let store = Arc::clone(&self.backend.store);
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
            let docs = self.backend.documents.lock("issue_report").await;
            docs.contains_key(&uri)
        };
        let doc = self.backend.read_document(&uri).await?;
        let dialect = if open {
            doc.dialect.clone()
        } else {
            self.backend.dialect_for_closed(&uri, &doc.text).await
        };
        let analysis = self
            .backend
            .analysis_for(&uri, Arc::clone(&doc.text), dialect.clone())
            .await;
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
    if name.starts_with("::") {
        name.to_owned()
    } else {
        format!("::{name}")
    }
}

/// `path` relative to `root` with `/` separators, climbing out of `root`
/// with `..` when it must; as written only when the two share no prefix (a
/// different drive).
fn relative_to(path: &Path, root: &Path) -> String {
    let parts: Vec<_> = path.components().collect();
    let base: Vec<_> = root.components().collect();
    let common = parts.iter().zip(&base).take_while(|(a, b)| a == b).count();
    if common == 0 {
        return path.display().to_string();
    }
    std::iter::repeat_n("..".into(), base.len() - common)
        .chain(
            parts[common..]
                .iter()
                .map(|c| c.as_os_str().to_string_lossy()),
        )
        .collect::<Vec<std::borrow::Cow<'_, str>>>()
        .join("/")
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
