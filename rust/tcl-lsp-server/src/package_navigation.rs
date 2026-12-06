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

//! Package routing for shared-index navigation and edits.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use tcl_compiler::analyser::{AnalysisResult, indirection::in_effect_within};
use tcl_lsp_core::package_resolver::{PackagePrefer, PackageResolver};
use tcl_lsp_core::source_graph::RunPoint;
use tcl_lsp_core::workspace_index::{SourceOrder, WorkspaceIndex, WorkspacePackageRequire};

use crate::canonical_file_uri;

pub(super) struct Selection {
    pub(super) revision: u64,
    pub(super) files: Vec<PathBuf>,
    excluded: HashSet<String>,
}

impl Selection {
    pub(super) fn excludes(&self, uri: &str) -> bool {
        self.excluded.contains(uri)
    }

    pub(super) fn retain_definition_targets<T>(
        &self,
        targets: &mut Vec<T>,
        target_uri: impl Fn(&T) -> &str,
    ) {
        let selected: HashSet<_> = self
            .files
            .iter()
            .filter_map(|file| uri_for_path(file))
            .collect();
        let has_selected_target = targets
            .iter()
            .any(|target| selected.contains(target_uri(target)));
        targets.retain(|target| {
            if has_selected_target {
                selected.contains(target_uri(target))
            } else {
                !self.excluded.contains(target_uri(target))
            }
        });
    }
}

pub(super) struct Navigation<'a> {
    index: &'a WorkspaceIndex,
    resolver: &'a PackageResolver,
    default_prefer: PackagePrefer,
    sources: Arc<SourceOrder>,
}

impl<'a> Navigation<'a> {
    pub(super) fn new(
        index: &'a WorkspaceIndex,
        resolver: &'a PackageResolver,
        default_prefer: PackagePrefer,
    ) -> Self {
        let sources = index.source_order();
        Self {
            index,
            resolver,
            default_prefer,
            sources,
        }
    }

    pub(super) fn selection(&self, uri: &str, at: u32, analysis: &AnalysisResult) -> Selection {
        let query = RunPoint {
            uri,
            at,
            enclosing_body: analysis.innermost_definition_body_span(at),
        };
        let mut routes = self.routes(query, None, false);
        for require in &analysis.package_requires {
            let event = RunPoint {
                uri,
                at: require.range.start(),
                enclosing_body: analysis.innermost_definition_body_span(require.range.start()),
            };
            if !runs_before_in_document(event, query) {
                continue;
            }
            let prefer = tcl_lsp_core::package_resolver::package_prefer_at(
                analysis,
                require.range.start(),
                self.prefer_at(event),
            );
            let files = self.resolver.resolve_require_for_tcl(
                &require.name,
                require.version.as_deref(),
                require.exact,
                prefer,
                tcl_dialect::TclVersion::from_dialect(Some(&analysis.dialect)),
            );
            routes.entry(require.name.clone()).or_default().add(files);
        }
        let mut selection = Selection {
            revision: self.resolver.revision(),
            files: Vec::new(),
            excluded: HashSet::new(),
        };
        let mut selected = HashSet::new();
        for (name, route) in routes {
            selection
                .excluded
                .extend(self.resolver.provider_files(&name).filter_map(uri_for_path));
            for file in route.files.into_iter().flatten() {
                if let Some(uri) = uri_for_path(&file)
                    && selected.insert(uri)
                {
                    selection.files.push(file);
                }
            }
        }
        selection.excluded.retain(|uri| !selected.contains(uri));
        selection.files.sort();
        selection
    }

    /// Infer which editions own this name from its indexed declaration sites,
    /// then narrow them by the require at the request site.
    pub(super) fn symbol(&self, qualified: &str, origin: RunPoint<'_>) -> Option<SymbolScope> {
        let declarations: HashSet<_> = self
            .index
            .proc_definitions_qualified(qualified, "")
            .into_iter()
            .map(|p| p.uri.as_str())
            .chain(
                self.index
                    .class_definitions_qualified(qualified, "")
                    .into_iter()
                    .map(|c| c.uri.as_str()),
            )
            .collect();
        let providers: HashMap<_, HashSet<_>> = self
            .resolver
            .package_names()
            .into_iter()
            .filter_map(|name| {
                let files: HashSet<_> = self
                    .resolver
                    .provider_files(name)
                    .filter_map(uri_for_path)
                    .collect();
                files
                    .iter()
                    .any(|uri| declarations.contains(uri.as_str()))
                    .then(|| (name.to_owned(), files))
            })
            .collect();
        if providers.is_empty() {
            return None;
        }
        let names = providers.keys().cloned().collect();
        let mut scope = SymbolScope {
            providers,
            names,
            selected: HashSet::new(),
            ambiguous: false,
        };
        let provider_route = self.provider_route(&scope.names, origin.uri);
        if !provider_route.files.is_empty() {
            scope.ambiguous = provider_route.files.len() > 1;
            scope.selected.extend(
                provider_route
                    .files
                    .into_iter()
                    .flatten()
                    .filter_map(|path| uri_for_path(&path)),
            );
            return Some(scope);
        }
        if declarations.contains(origin.uri) {
            return None;
        }
        let routes = self.routes(origin, Some(&scope.names), true);
        if routes.is_empty() {
            scope.selected.extend(
                declarations
                    .into_iter()
                    .filter(|uri| scope.providers.values().any(|files| files.contains(*uri)))
                    .map(str::to_owned),
            );
            scope.ambiguous = scope.selected.len() > 1;
        } else {
            for route in routes.into_values() {
                scope.ambiguous |= route.files.len() > 1;
                scope.selected.extend(
                    route
                        .files
                        .into_iter()
                        .flatten()
                        .filter_map(|path| uri_for_path(&path)),
                );
            }
            scope.ambiguous |= scope
                .selected
                .iter()
                .filter(|uri| declarations.contains(uri.as_str()))
                .count()
                > 1;
        }
        Some(scope)
    }

    // A declaration or internal call in one implementation file belongs to
    // the release that loaded it, including that edition's companion files.
    fn provider_route(&self, names: &HashSet<String>, uri: &str) -> Routes {
        let mut routes = Routes::default();
        for name in names {
            for registration in self.resolver.declarations(name) {
                if registration
                    .source_files
                    .iter()
                    .any(|path| uri_for_path(path).as_deref() == Some(uri))
                {
                    routes.add(registration.source_files.clone());
                }
            }
        }
        routes
    }

    pub(super) fn filter_rename(
        &self,
        qualified: &str,
        new_name: &str,
        origin: RunPoint<'_>,
        mut intents: Vec<tcl_lsp_core::rename::WorkspaceTextEdit>,
    ) -> Option<Vec<tcl_lsp_core::rename::WorkspaceTextEdit>> {
        let Some(scope) = self.symbol(qualified, origin) else {
            return Some(intents);
        };
        if scope.ambiguous || scope.selected.is_empty() {
            return None;
        }
        let bodies: HashMap<_, _> = self
            .index
            .invocations_of(qualified, "")
            .into_iter()
            .map(|call| ((call.uri.as_str(), call.range.start()), call.enclosing_body))
            .chain(
                self.index
                    .link_target_sites(qualified, "")
                    .into_iter()
                    .map(|(uri, span, body)| ((uri, span.start()), body)),
            )
            .collect();
        let declarations: HashSet<_> = self
            .index
            .proc_definitions_qualified(qualified, "")
            .into_iter()
            .map(|p| (p.uri.as_str(), p.name_span))
            .chain(
                self.index
                    .class_definitions_qualified(qualified, "")
                    .into_iter()
                    .map(|c| (c.uri.as_str(), c.name_span)),
            )
            .collect();
        let mut ambiguous = false;
        intents.retain(|edit| {
            let at = edit.span.start();
            if declarations.contains(&(edit.uri.as_str(), edit.span)) {
                return scope.is_provider(&edit.uri);
            }
            let body = bodies.get(&(edit.uri.as_str(), at)).copied().flatten();
            let site = scope.site(self, &edit.uri, at, body);
            ambiguous |= site == Site::Ambiguous;
            site == Site::Selected
        });
        if ambiguous {
            return None;
        }
        self.add_import_rename_edits(qualified, new_name, &scope, &mut intents)?;
        Some(intents)
    }

    fn add_import_rename_edits(
        &self,
        qualified: &str,
        new_name: &str,
        scope: &SymbolScope,
        intents: &mut Vec<tcl_lsp_core::rename::WorkspaceTextEdit>,
    ) -> Option<()> {
        use tcl_lsp_core::rename::WorkspaceTextEdit;
        let imports: Vec<_> = self
            .index
            .exact_imports_of(qualified)
            .into_iter()
            .filter(|link| {
                link.import_gate.as_ref().is_some_and(|gate| {
                    scope.site(self, &link.uri, gate.at, gate.enclosing_body) == Site::Selected
                })
            })
            .collect();
        if imports.is_empty() {
            return Some(());
        }
        if imports
            .iter()
            .any(|link| self.index.import_name_conflicts(link, new_name))
        {
            return None;
        }

        let (_, old_name) = tcl_compiler::naming::key_holder_and_tail(qualified);
        let mut exported = false;
        for export in self
            .index
            .exports_of(qualified)
            .filter(|export| scope.is_provider(&export.uri))
        {
            if export.pattern == old_name {
                exported = true;
                intents.push(WorkspaceTextEdit {
                    uri: export.uri.clone(),
                    span: export.range,
                    new_text: new_name.to_owned(),
                });
            } else if export.matches(new_name) {
                exported = true;
            }
        }
        if !exported {
            return None;
        }

        let direct: HashSet<_> = self
            .index
            .invocations_of(qualified, "")
            .into_iter()
            .map(|call| (call.uri.as_str(), call.range.start()))
            .collect();
        for (call, proven) in self.index.calls_with_exact_import(qualified, &imports) {
            if direct.contains(&(call.uri.as_str(), call.range.start())) {
                continue;
            }
            let Some(name) = call
                .name
                .rsplit("::")
                .next()
                .filter(|name| *name == old_name)
            else {
                continue;
            };
            let point = RunPoint {
                uri: &call.uri,
                at: call.range.start(),
                enclosing_body: call.enclosing_body,
            };
            match scope.site(self, point.uri, point.at, point.enclosing_body) {
                Site::Other => continue,
                Site::Ambiguous => return None,
                Site::Selected => {}
            }
            if !proven || call.indirect || !call.rename_safe {
                return None;
            }
            let prefix = &call.name[..call.name.len() - name.len()];
            intents.push(WorkspaceTextEdit {
                uri: call.uri.clone(),
                span: call.range,
                new_text: format!("{prefix}{new_name}"),
            });
        }
        Some(())
    }

    fn routes(
        &self,
        query: RunPoint<'_>,
        names: Option<&HashSet<String>>,
        include_local: bool,
    ) -> HashMap<String, Routes> {
        let mut routes = HashMap::<_, Routes>::new();
        for require in self
            .source_documents(query.uri)
            .flat_map(|uri| self.index.document_package_requires(uri))
        {
            if (!include_local && require.uri == query.uri)
                || names.is_some_and(|names| !names.contains(&require.name))
                || !self.can_precede(require, query)
            {
                continue;
            }
            let target =
                tcl_dialect::TclVersion::from_dialect(self.index.document_dialect(&require.uri));
            let files = self.resolver.resolve_require_for_tcl(
                &require.name,
                require.version.as_deref(),
                require.exact,
                self.prefer_at(require_point(require)),
                target,
            );
            routes.entry(require.name.clone()).or_default().add(files);
        }
        routes
    }

    fn prefer_at(&self, point: RunPoint<'_>) -> PackagePrefer {
        if self.default_prefer == PackagePrefer::Latest
            || self.preferences(point).any(|row| {
                self.sources.order.has_run(
                    RunPoint {
                        uri: &row.uri,
                        at: row.at,
                        enclosing_body: row.enclosing_body,
                    },
                    point,
                ) == Some(true)
            })
        {
            PackagePrefer::Latest
        } else {
            PackagePrefer::Stable
        }
    }

    fn preferences<'b>(
        &'b self,
        point: RunPoint<'b>,
    ) -> impl Iterator<Item = &'b tcl_lsp_core::workspace_index::WorkspacePackagePrefer> {
        self.source_documents(point.uri)
            .flat_map(|uri| self.index.document_package_prefers(uri))
    }

    fn source_documents<'b>(&'b self, uri: &'b str) -> impl Iterator<Item = &'b str> {
        let component = self.sources.component(uri);
        component
            .into_iter()
            .flatten()
            .map(String::as_str)
            .chain(component.is_none().then_some(uri))
    }

    fn can_precede(&self, require: &WorkspacePackageRequire, query: RunPoint<'_>) -> bool {
        let event = require_point(require);
        if require.conditional && event.uri != query.uri {
            return false;
        }
        if event.uri == query.uri {
            return runs_before_in_document(event, query);
        }
        if event.enclosing_body.is_none()
            && let Some(already_ran) = self.sources.order.has_run(event, query)
        {
            return already_ran;
        }
        // RunOrder declines a comparison with multiple source entry sites.
        // Keep possible ancestral routes so callers shared by two releases
        // can be reported as references and rejected for rename.
        let mut visited = HashSet::from([query.uri]);
        let mut pending = vec![query.uri];
        while let Some(child) = pending.pop() {
            for edge in self.sources.edges.iter().filter(|edge| edge.child == child) {
                if edge.parent == event.uri {
                    let source_site = RunPoint {
                        uri: &edge.parent,
                        at: edge.at,
                        enclosing_body: edge.enclosing_body,
                    };
                    if runs_before_in_document(event, source_site) {
                        return true;
                    }
                } else if visited.insert(&edge.parent) {
                    pending.push(&edge.parent);
                }
            }
        }
        false
    }
}

fn uri_for_path(path: &std::path::Path) -> Option<String> {
    canonical_file_uri(path).map(|uri| uri.as_str().to_owned())
}

// A require in a proc body only establishes a load within that invocation.
// The order of proc declarations alone says nothing about when they run.
fn runs_before_in_document(event: RunPoint<'_>, query: RunPoint<'_>) -> bool {
    (event.enclosing_body.is_none() || event.enclosing_body == query.enclosing_body)
        && in_effect_within(event.at, query.at, query.enclosing_body)
}

fn require_point(require: &WorkspacePackageRequire) -> RunPoint<'_> {
    RunPoint {
        uri: &require.uri,
        at: require.at,
        enclosing_body: require.enclosing_body,
    }
}

#[derive(Default)]
struct Routes {
    files: Vec<Vec<PathBuf>>,
}

impl Routes {
    fn add(&mut self, mut files: Vec<PathBuf>) {
        files.sort();
        if !self.files.contains(&files) {
            self.files.push(files);
        }
    }
}

pub(super) struct SymbolScope {
    providers: HashMap<String, HashSet<String>>,
    names: HashSet<String>,
    selected: HashSet<String>,
    pub(super) ambiguous: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Site {
    Selected,
    Other,
    Ambiguous,
}

impl SymbolScope {
    pub(super) fn is_provider(&self, uri: &str) -> bool {
        self.selected.contains(uri)
    }

    pub(super) fn site(
        &self,
        navigation: &Navigation<'_>,
        uri: &str,
        at: u32,
        enclosing_body: Option<tcl_lexer::Span>,
    ) -> Site {
        if self.selected.contains(uri) {
            return Site::Selected;
        }
        if self.providers.values().any(|files| files.contains(uri)) {
            return Site::Other;
        }
        let routes = navigation.routes(
            RunPoint {
                uri,
                at,
                enclosing_body,
            },
            Some(&self.names),
            true,
        );
        if routes.is_empty() {
            return if self
                .providers
                .values()
                .all(|files| files.is_subset(&self.selected))
            {
                Site::Selected
            } else {
                Site::Other
            };
        }
        let mut matching = false;
        let mut different = false;
        for route in routes.into_values() {
            for files in route.files {
                let overlaps = files
                    .iter()
                    .filter_map(|path| uri_for_path(path))
                    .any(|uri| self.selected.contains(&uri));
                matching |= overlaps;
                different |= !overlaps;
            }
        }
        match (matching, different) {
            (true, true) => Site::Ambiguous,
            (true, false) => Site::Selected,
            (false, _) => Site::Other,
        }
    }
}
