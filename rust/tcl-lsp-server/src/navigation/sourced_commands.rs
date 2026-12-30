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

//! Commands of a file that a `source` in a namespace runs there.
//!
//! `namespace eval ::x {source b.tcl}` makes `proc helper` of `b.tcl` the
//! command `::x::helper`. Where the file has a source view the index holds that
//! name. It has none where the path is computed or another `source` runs first;
//! the names are then worked out here, for one command at a time.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::positions::span_to_range;
use tcl_lexer::{LineIndex, Span};
use tcl_lsp_session::positions::{lift_lsp_range, line_col_to_byte_offset};
use tcl_syntax::naming::{key_holder_and_tail, key_tail, unroot_rooted_key};
use tower_lsp_server::ls_types::{Location, Position, Uri};

use crate::documents::DocumentSourceResult;
use crate::{Backend, DocumentState};

fn same_name(left: &str, right: &str) -> bool {
    unroot_rooted_key(left).unwrap_or(left) == unroot_rooted_key(right).unwrap_or(right)
}

fn is_beneath(name: &str, namespace: &str) -> bool {
    let (mut holder, _) = key_holder_and_tail(name);
    while !matches!(holder, "" | "::") {
        if same_name(holder, namespace) {
            return true;
        }
        holder = key_holder_and_tail(holder).0;
    }
    false
}

/// The procedures and classes `analysis` declares, with their name words.
fn declarations(analysis: &AnalysisResult) -> impl Iterator<Item = (&str, Span)> {
    let procedures =
        (analysis.proc_declaration_sites.iter()).map(|(name, span)| (name.as_str(), *span));
    let classes =
        (analysis.all_classes.iter()).map(|(name, class)| (name.as_str(), class.name_span));
    procedures.chain(classes)
}

fn location(uri: &Uri, source: &str, span: Span) -> Location {
    Location {
        uri: uri.clone(),
        range: lift_lsp_range(span_to_range(source, &LineIndex::new_lsp(source), span)),
    }
}

/// The namespaces, other than the global one, that each file is sourced into.
type Homes = BTreeMap<String, BTreeSet<String>>;

/// The calls that [`Backend::sourced_calls`] finds.
#[derive(Default)]
pub(crate) struct SourcedCalls {
    /// The name that each call reaches, and the last part of its word.
    pub(crate) calls: Vec<(String, Location)>,
    /// A called name that another sourced file declares too. Its calls are not
    /// listed: the order the files run in decides which one each call reaches.
    pub(crate) contested: Option<String>,
}

impl Backend {
    /// Where each file runs, followed down from the files that no other one
    /// sources: a relative namespace starts in the one its own file runs in.
    async fn source_homes(&self) -> DocumentSourceResult<Homes> {
        let sites = {
            let index = self.session.workspace.workspace_index.read().await;
            if !index.has_source_edges() {
                return Ok(Homes::new());
            }
            index.source_sites()
        };
        let children: HashSet<&str> = sites
            .iter()
            .filter(|site| site.parent != site.child)
            .map(|site| site.child.as_str())
            .collect();
        let (nested, entries): (Vec<_>, Vec<_>) = sites
            .iter()
            .map(|site| site.parent.as_str())
            .partition(|parent| children.contains(parent));
        let mut homes = Homes::new();
        let mut seen = HashSet::new();
        // Files that source each other have no entry; they start on their own.
        for entry in entries.into_iter().chain(nested) {
            if seen.iter().any(|(file, _)| *file == entry) {
                continue;
            }
            let mut pending = vec![(entry, String::new(), vec![entry])];
            while let Some((file, namespace, chain)) = pending.pop() {
                if !seen.insert((file, namespace.clone())) {
                    continue;
                }
                let own: Vec<_> = sites.iter().filter(|site| site.parent == file).collect();
                let global = matches!(namespace.as_str(), "" | "::");
                if !global {
                    homes
                        .entry(file.to_owned())
                        .or_default()
                        .insert(namespace.clone());
                }
                let inside = if global || own.is_empty() {
                    HashMap::new()
                } else {
                    self.source_namespaces_run_in(file, &namespace).await?
                };
                for site in own {
                    if chain.contains(&site.child.as_str()) {
                        continue;
                    }
                    let reached = if global {
                        Some(&site.namespace)
                    } else {
                        inside.get(&site.at)
                    };
                    if let Some(reached) = reached {
                        let mut chain = chain.clone();
                        chain.push(&site.child);
                        pending.push((&site.child, reached.clone(), chain));
                    }
                }
            }
        }
        Ok(homes)
    }

    /// The namespace at each `source` of `file`, by the offset of its path
    /// word, when the file runs in `namespace`.
    async fn source_namespaces_run_in(
        &self,
        file: &str,
        namespace: &str,
    ) -> DocumentSourceResult<HashMap<u32, String>> {
        let Ok(uri) = file.parse::<Uri>() else {
            return Ok(HashMap::new());
        };
        let Some(doc) = self.read_document(&uri).await? else {
            return Ok(HashMap::new());
        };
        let namespace = namespace.to_owned();
        let found = crate::rt::spawn_blocking(move || {
            tcl_irules::analyser()
                .analyse_with_source_namespace(&doc.text, &doc.dialect, &namespace)
                .source_targets
                .iter()
                .map(|target| (target.range.start(), target.site_namespace.clone()))
                .collect()
        })
        .await;
        Ok(found.unwrap_or_default())
    }

    /// The last declaration of the command `name` in each file sourced into a
    /// namespace around it.
    async fn declared_as(&self, homes: &Homes, name: &str) -> DocumentSourceResult<Vec<Location>> {
        let mut found = Vec::new();
        for (file, namespaces) in homes {
            let Some(uri) = file.parse::<Uri>().ok() else {
                continue;
            };
            for namespace in namespaces.iter().filter(|space| is_beneath(name, space)) {
                let Some(owner) = self.read_document(&uri).await? else {
                    break;
                };
                if !owner.text.contains(key_tail(name)) {
                    break;
                }
                let declared = self.declarations_run_in(&owner, namespace).await;
                if let Some((_, span)) = declared.iter().rfind(|(own, _)| same_name(own, name)) {
                    found.push(location(&uri, &owner.text, *span));
                    break;
                }
            }
        }
        Ok(found)
    }

    /// The declarations of `doc` as they are named when the file runs in
    /// `namespace`.
    async fn declarations_run_in(
        &self,
        doc: &DocumentState,
        namespace: &str,
    ) -> Vec<(String, Span)> {
        let (text, dialect) = (doc.text.clone(), doc.dialect.clone());
        let namespace = namespace.to_owned();
        crate::rt::spawn_blocking(move || {
            let analysis =
                tcl_irules::analyser().analyse_with_source_namespace(&text, &dialect, &namespace);
            declarations(&analysis)
                .map(|(name, span)| (name.to_owned(), span))
                .collect()
        })
        .await
        .unwrap_or_default()
    }

    /// The declaration that the call at `position` reaches in a file sourced
    /// into a namespace, where no indexed command has the name. None where two
    /// such files declare it: the order they run in decides.
    pub(crate) async fn sourced_declaration(
        &self,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        position: Position,
    ) -> DocumentSourceResult<Option<Location>> {
        let Some(call) = line_col_to_byte_offset(&doc.text, position.line, position.character)
            .and_then(|offset| {
                analysis.command_invocations.iter().find(|call| {
                    let word = call.range.as_range();
                    word.start <= offset && offset <= word.end && !call.indirect
                })
            })
            .filter(|call| call.resolved_definition.is_none())
        else {
            return Ok(None);
        };
        let names = {
            let index = self.session.workspace.workspace_index.read().await;
            if !index.has_source_edges() {
                return Ok(None);
            }
            (call.resolution_candidates.iter())
                .take_while(|name| !index.workspace_command_exists(name))
                .cloned()
                .collect::<Vec<_>>()
        };
        let homes = self.source_homes().await?;
        for name in &names {
            let mut declared = self.declared_as(&homes, name).await?;
            if declared.len() > 1 {
                return Ok(None);
            }
            if let Some(only) = declared.pop() {
                return Ok(Some(only));
            }
        }
        Ok(None)
    }

    /// The calls, in every document, of the command declared at `position` by
    /// the names it has only where its file is sourced into a namespace. Each
    /// has that name and the place of the last part of the word.
    pub(crate) async fn sourced_calls(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        position: Position,
    ) -> DocumentSourceResult<SourcedCalls> {
        let homes = self.source_homes().await?;
        let Some((own_homes, offset)) = homes.get(uri.as_str()).zip(
            line_col_to_byte_offset(&doc.text, position.line, position.character)
                .and_then(|offset| u32::try_from(offset).ok()),
        ) else {
            return Ok(SourcedCalls::default());
        };
        let covers = |span: Span| (span.start()..=span.end()).contains(&offset);
        let called = analysis
            .command_invocations
            .iter()
            .find(|call| covers(call.range))
            .and_then(|call| call.resolved_qualified_name.as_deref());
        let Some((own, declared)) = declarations(analysis).find(|&(name, span)| {
            covers(span) || called.is_some_and(|called| same_name(called, name))
        }) else {
            return Ok(SourcedCalls::default());
        };
        let mut sites = Vec::new();
        let mut contested = None;
        for namespace in own_homes {
            let names = self.declarations_run_in(doc, namespace).await;
            let Some((name, _)) = names.into_iter().find(|(_, span)| *span == declared) else {
                continue;
            };
            if same_name(&name, own) {
                continue;
            }
            let index = self.session.workspace.workspace_index.read().await;
            if index.workspace_command_exists(&name) {
                continue;
            }
            let calls: Vec<_> = index
                .invocations()
                .filter(|call| !call.indirect && key_tail(&call.name) == key_tail(&name))
                .filter(|call| {
                    (call.resolution_candidates.iter())
                        .find(|own| same_name(own, &name) || index.workspace_command_exists(own))
                        .is_some_and(|reached| same_name(reached, &name))
                })
                .map(|call| (call.uri.clone(), call.range, name.clone()))
                .collect();
            drop(index);
            if calls.is_empty() {
                continue;
            }
            if (self.declared_as(&homes, &name).await?.iter()).any(|other| other.uri != *uri) {
                contested = Some(name);
            } else {
                sites.extend(calls);
            }
        }
        let mut locations = Vec::new();
        for (owner, word, name) in sites {
            let Ok(owner) = owner.parse::<Uri>() else {
                continue;
            };
            let Some(document) = self.read_document(&owner).await? else {
                continue;
            };
            let Some(start) = u32::try_from(key_tail(&name).len())
                .ok()
                .and_then(|tail| word.end().checked_sub(tail))
            else {
                continue;
            };
            let found = location(&owner, &document.text, Span::new(start, word.end()));
            if !locations.iter().any(|(_, listed)| *listed == found) {
                locations.push((name, found));
            }
        }
        Ok(SourcedCalls {
            calls: locations,
            contested,
        })
    }
}
