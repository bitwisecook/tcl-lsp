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

use tcl_compiler::analyser::namespace_exports::admits;
use tcl_compiler::analyser::{AnalysisResult, indirection::in_effect_within};
use tcl_lsp_core::import_rename::lost_export;
use tcl_lsp_core::package_resolver::{PackagePrefer, PackageResolver};
use tcl_lsp_core::rename::WorkspaceTextEdit;
use tcl_lsp_core::rename_safety::RenameRefusal;
use tcl_lsp_core::source_graph::RunPoint;
use tcl_lsp_core::workspace_index::{
    SourceOrder, WorkspaceIndex, WorkspaceInvocation, WorkspacePackageRequire,
};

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

/// A command's rename. `covered` is the document whose own edits are made
/// from its text, or empty.
#[derive(Clone, Copy)]
struct Renamed<'a> {
    qualified: &'a str,
    new_name: &'a str,
    covered: &'a str,
}

fn refusal(reason: String) -> RenameRefusal {
    RenameRefusal {
        reason,
        range: None,
    }
}

fn file_name(uri: &str) -> &str {
    uri.rsplit('/').next().unwrap_or(uri)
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
        covered: &str,
        mut intents: Vec<WorkspaceTextEdit>,
    ) -> Result<Option<Vec<WorkspaceTextEdit>>, RenameRefusal> {
        let renamed = Renamed {
            qualified,
            new_name,
            covered,
        };
        let Some(scope) = self.symbol(qualified, origin) else {
            intents.extend(self.import_rename_edits(renamed, None)?);
            return Ok(Some(intents));
        };
        if scope.ambiguous || scope.selected.is_empty() {
            return Ok(None);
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
            return Ok(None);
        }
        intents.extend(self.import_rename_edits(renamed, Some(&scope))?);
        Ok(Some(intents))
    }

    /// The edits that let every import of the command, and every call through
    /// one, follow its rename.
    fn import_rename_edits(
        &self,
        renamed: Renamed<'_>,
        scope: Option<&SymbolScope>,
    ) -> Result<Vec<WorkspaceTextEdit>, RenameRefusal> {
        let Renamed {
            qualified,
            new_name,
            covered,
        } = renamed;
        let (own, old_name) = tcl_compiler::naming::key_holder_and_tail(qualified);
        let own = tcl_compiler::naming::normalise_qualified_name(own);
        let site = |point: RunPoint<'_>| {
            scope.map_or(Site::Selected, |scope| {
                scope.site(self, point.uri, point.at, point.enclosing_body)
            })
        };
        let imports: Vec<_> = self
            .index
            .imports_taking(qualified)
            .into_iter()
            .filter(|import| site(import.point()) == Site::Selected)
            .collect();
        let mut namespaces: HashSet<String> = imports
            .iter()
            .map(|import| tcl_compiler::naming::normalise_qualified_name(&import.ns))
            .collect();
        let mut edits = Vec::new();
        for import in &imports {
            if !admits(&import.tail, new_name) && import.word.is_none() {
                return Err(refusal(format!(
                    "`namespace import {}::{}` in {} does not match `{new_name}`",
                    import.source_ns,
                    import.tail,
                    file_name(&import.uri)
                )));
            }
            if self.index.name_taken_in(&import.uri, &import.ns, new_name) {
                return Err(refusal(format!(
                    "the import in {} would then meet the command `{new_name}` that `{}` already \
                     has",
                    file_name(&import.uri),
                    import.ns
                )));
            }
            if let Some(span) = import.word.filter(|_| import.uri != covered) {
                edits.push(WorkspaceTextEdit {
                    uri: import.uri.clone(),
                    span,
                    new_text: tcl_compiler::naming::qualify(&import.source_ns, new_name),
                });
            }
        }
        if !imports.is_empty() {
            self.add_imported_calls(renamed, &namespaces, site, &mut edits)?;
        }
        namespaces.insert(own.clone());
        if let Some(uri) = self.index.forgets_by_name(&namespaces, old_name)
            && uri != covered
        {
            return Err(refusal(format!(
                "{} takes the import away with `namespace forget`, which would keep the old name",
                file_name(uri)
            )));
        }
        let provides =
            |ns: &str, uri: &str| ns != own || scope.is_none_or(|scope| scope.is_provider(uri));
        match self
            .index
            .export_words_after_rename(&namespaces, (old_name, new_name), provides)
        {
            Ok(words) => edits.extend(words.into_iter().filter(|(uri, _)| *uri != covered).map(
                |(uri, span)| WorkspaceTextEdit {
                    uri: uri.to_owned(),
                    span,
                    new_text: new_name.to_owned(),
                },
            )),
            Err((ns, pattern)) if !imports.is_empty() => {
                return Err(refusal(lost_export(&ns, &pattern, new_name)));
            }
            Err(_) => {}
        }
        Ok(edits)
    }

    fn add_imported_calls(
        &self,
        renamed: Renamed<'_>,
        importing: &HashSet<String>,
        site: impl Fn(RunPoint<'_>) -> Site,
        edits: &mut Vec<WorkspaceTextEdit>,
    ) -> Result<(), RenameRefusal> {
        let Renamed {
            qualified,
            new_name,
            covered,
        } = renamed;
        let old_name = tcl_compiler::naming::key_tail(qualified);
        let at = |call: &WorkspaceInvocation| (call.uri.clone(), call.range.start());
        let direct: HashSet<_> = self
            .index
            .invocations_of(qualified, covered)
            .into_iter()
            .map(at)
            .collect();
        let through = self.index.calls_through_imports(qualified);
        let proven: HashSet<_> = through.iter().map(|call| at(call)).collect();
        // A call the workspace links to the command without a live import.
        let unproven = self
            .index
            .linked_invocations_of(qualified, covered)
            .into_iter()
            .filter(|call| {
                !proven.contains(&at(call))
                    && tcl_compiler::naming::key_tail(&call.name) == old_name
                    && call.resolution_candidates.iter().any(|name| {
                        let (ns, _) = tcl_compiler::naming::key_holder_and_tail(name);
                        importing.contains(&tcl_compiler::naming::normalise_qualified_name(ns))
                    })
            });
        for call in through.iter().copied().chain(unproven) {
            if call.uri == covered || direct.contains(&at(call)) {
                continue;
            }
            match site(RunPoint {
                uri: &call.uri,
                at: call.range.start(),
                enclosing_body: call.enclosing_body,
            }) {
                Site::Other => continue,
                Site::Selected if proven.contains(&at(call)) && !call.indirect => {}
                Site::Selected | Site::Ambiguous => {
                    return Err(refusal(format!(
                        "{} calls `{}` through an import that may be another command there",
                        file_name(&call.uri),
                        call.name
                    )));
                }
            }
            let prefix = &call.name[..call.name.len() - old_name.len()];
            edits.push(WorkspaceTextEdit {
                uri: call.uri.clone(),
                span: call.range,
                new_text: format!("{prefix}{new_name}"),
            });
        }
        Ok(())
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

    /// Whether the code at `at` gets the command from another release: its
    /// file is a part of one, or requires one.
    pub(super) fn is_of_another_release(
        &self,
        navigation: &Navigation<'_>,
        point: RunPoint<'_>,
    ) -> bool {
        let is_part = self
            .providers
            .values()
            .any(|files| files.contains(point.uri));
        let requires = || !navigation.routes(point, Some(&self.names), true).is_empty();
        !self.ambiguous
            && (is_part || requires())
            && self.site(navigation, point.uri, point.at, point.enclosing_body) == Site::Other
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
