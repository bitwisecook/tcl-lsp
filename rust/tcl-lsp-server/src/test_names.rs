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

//! Tests, test constraints and match modes across the files linked by
//! `source`. The rules are [`tcl_lsp_core::test_symbol`]'s.

use std::collections::HashMap;
use std::fmt::Write as _;

use tcl_compiler::analyser::{AnalysisResult, TestNameUse};
use tcl_lexer::Span;
use tcl_lsp_core::hover::{Hover, HoverKind};
use tcl_lsp_core::rename_safety::RenameRefusal;
use tcl_lsp_core::test_symbol::{self, FileText, NameInFile};
use tcl_lsp_core::workspace_index::WorkspaceIndex;
use tcl_registry::CommandRegistry;
use tower_lsp_server::ls_types::{Location, Position, TextEdit, Uri};

use crate::{Backend, DocumentState, lift_span};

fn borrowed(linked: &[(String, TestNameUse)]) -> Vec<NameInFile<'_>> {
    linked
        .iter()
        .map(|(uri, name)| (uri.as_str(), name))
        .collect()
}

impl Backend {
    pub(super) fn test_name<'a>(
        source: &str,
        analysis: &'a AnalysisResult,
        pos: Position,
    ) -> Option<&'a TestNameUse> {
        test_symbol::test_name_at_position(source, analysis, pos.line, pos.character)
    }

    /// Hover for a word that can only name a namespace, a test, a constraint
    /// or a match mode. `None` for any other word.
    pub(super) async fn settled_name_hover(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> Option<Option<Hover>> {
        if let Some(cell) = Self::namespace_cell(&doc.text, analysis, pos) {
            return Some(self.namespace_hover(uri, analysis, &cell).await);
        }
        let name = Self::test_name(&doc.text, analysis, pos)?;
        Some(Some(self.test_name_hover(uri, doc, analysis, name).await))
    }

    /// References for a word [`Self::settled_name_hover`] answers for.
    pub(super) async fn settled_name_references(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
        include_definitions: bool,
    ) -> Option<Vec<Location>> {
        if let Some(cell) = Self::namespace_cell(&doc.text, analysis, pos) {
            return Some(
                self.namespace_reference_locations(uri, analysis, &cell, include_definitions)
                    .await,
            );
        }
        let name = Self::test_name(&doc.text, analysis, pos)?;
        Some(
            self.test_name_references(uri, analysis, name, include_definitions)
                .await,
        )
    }

    /// The names in the files linked to `uri`; none for a test, which belongs
    /// to its own file.
    async fn linked_test_names(
        &self,
        uri: &Uri,
        target: &TestNameUse,
    ) -> Vec<(String, TestNameUse)> {
        if !test_symbol::is_shared(target.kind) {
            return Vec::new();
        }
        let _rehoming_guard = self.rehomed_index_guard().await;
        let index = self.workspace_index.read().await;
        index
            .linked_test_names(uri.as_str())
            .into_iter()
            .filter(|(_, name)| name.kind == target.kind && name.name == target.name)
            .map(|(uri, name)| (uri.to_owned(), name.clone()))
            .collect()
    }

    /// The document's own definitions, or else those of the linked files.
    pub(super) async fn test_name_definitions(
        &self,
        uri: &Uri,
        analysis: &AnalysisResult,
        target: &TestNameUse,
    ) -> Vec<Location> {
        let mut targets: Vec<(String, Span)> = test_symbol::definition_spans(analysis, target)
            .into_iter()
            .map(|span| (uri.as_str().to_owned(), span))
            .collect();
        if targets.is_empty() {
            let linked = self.linked_test_names(uri, target).await;
            targets.extend(
                linked
                    .into_iter()
                    .filter(|(_, name)| name.defines)
                    .map(|(uri, name)| (uri, name.span)),
            );
        }
        self.resolve_target_locations(targets).await
    }

    async fn test_name_references(
        &self,
        uri: &Uri,
        analysis: &AnalysisResult,
        target: &TestNameUse,
        include_definitions: bool,
    ) -> Vec<Location> {
        let mut targets: Vec<(String, Span)> =
            test_symbol::occurrences(analysis, target, include_definitions)
                .into_iter()
                .map(|(span, _)| (uri.as_str().to_owned(), span))
                .collect();
        let linked = self.linked_test_names(uri, target).await;
        targets.extend(
            linked
                .into_iter()
                .filter(|(_, name)| include_definitions || !name.defines)
                .map(|(uri, name)| (uri, name.span)),
        );
        self.resolve_target_locations(targets).await
    }

    async fn test_name_hover(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        target: &TestNameUse,
    ) -> Hover {
        let registry = self.registry_for_dialect(&doc.dialect).await;
        let linked = self.linked_test_names(uri, target).await;
        let linked = borrowed(&linked);
        Hover {
            value: test_symbol::hover_text(&doc.text, analysis, Some(&registry), target, &linked)
                .unwrap_or_else(|| test_symbol::undefined_hover_text(target)),
            kind: HoverKind::Markdown,
        }
    }

    /// A refusal that names the line of `span` in `file`, which is `doc` at
    /// `uri` or a file linked to it.
    async fn refusal_in(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        reason: String,
        file: &str,
        span: Span,
    ) -> RenameRefusal {
        let other = match file.parse::<Uri>() {
            Ok(file) if file != *uri => self.read_document(&file).await,
            _ => Some(doc.clone()),
        };
        let Some(other) = other else {
            return RenameRefusal {
                reason,
                range: None,
            };
        };
        RenameRefusal::at(reason, &other.text, &other.line_index, Some(span)).placed_in(file)
    }

    /// Rename `target` in its own file and, for a constraint or a match mode,
    /// in the files linked to it, or say why not.
    pub(super) async fn rename_test_name(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        target: &TestNameUse,
        new_name: &str,
        index: &WorkspaceIndex,
    ) -> Result<HashMap<Uri, Vec<TextEdit>>, RenameRefusal> {
        let refusal = |reason| RenameRefusal {
            reason,
            range: None,
        };
        let registry = self.registry_for_dialect(&doc.dialect).await;
        let mut program: Vec<NameInFile<'_>> = analysis
            .test_names
            .iter()
            .map(|name| (uri.as_str(), name))
            .collect();
        if test_symbol::is_shared(target.kind) {
            program.extend(index.linked_test_names(uri.as_str()));
        }
        let targets =
            test_symbol::rename_targets(analysis, Some(&registry), target, new_name, &program);
        let targets = match targets {
            Ok(targets) => targets,
            Err((reason, None)) => return Err(refusal(reason)),
            Err((reason, Some((file, name)))) => {
                return Err(self.refusal_in(uri, doc, reason, file, name.span).await);
            }
        };
        self.nothing_left_behind(uri, doc, &registry, target, new_name, (analysis, index))
            .await?;
        let mut spans: HashMap<&str, Vec<Span>> = HashMap::new();
        for (file, span) in targets {
            spans.entry(file).or_default().push(span);
        }
        let mut changes = HashMap::new();
        for (file, mut spans) in spans {
            spans.sort_unstable_by_key(|span| span.start());
            spans.dedup();
            let stale = || {
                refusal(format!(
                    "cannot rename `{}`: {file} has changed.",
                    target.name
                ))
            };
            let file_uri: Uri = file.parse().map_err(|_| stale())?;
            let other = if file == uri.as_str() {
                doc.clone()
            } else {
                self.read_document(&file_uri).await.ok_or_else(stale)?
            };
            let written = |span: &Span| {
                other.text.get(span.start() as usize..span.end() as usize) == Some(&target.name)
            };
            if !spans.iter().all(written) {
                return Err(stale());
            }
            let edits = spans
                .into_iter()
                .map(|span| TextEdit {
                    range: lift_span(&other.text, &other.line_index, span),
                    new_text: new_name.to_owned(),
                })
                .collect();
            changes.insert(file_uri, edits);
        }
        Ok(changes)
    }

    /// Refuse when a file of the workspace names `target` where the rename
    /// does not reach.
    async fn nothing_left_behind(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        registry: &CommandRegistry,
        target: &TestNameUse,
        new_name: &str,
        (analysis, index): (&AnalysisResult, &WorkspaceIndex),
    ) -> Result<(), RenameRefusal> {
        let mut by_document = index.test_names_by_document();
        by_document.insert(uri.as_str(), analysis.test_names.iter().collect());
        let order = index.source_order();
        let linked = order.component(uri.as_str()).unwrap_or_default();
        let mut files = index.document_uris();
        files.extend(by_document.keys().map(|&file| file.to_owned()));
        files.sort_unstable();
        files.dedup();
        for file in files {
            let own = file == uri.as_str();
            let other = if own {
                Some(doc.clone())
            } else if let Ok(parsed) = file.parse() {
                self.read_document(&parsed).await
            } else {
                None
            };
            let Some(other) = other else {
                continue;
            };
            let names = by_document
                .get(file.as_str())
                .map_or(&[][..], Vec::as_slice);
            let is_linked = own || linked.contains(&file);
            let text = FileText {
                text: &other.text,
                names,
                linked: is_linked,
            };
            let mut left = test_symbol::place_left_behind(registry, target, new_name, text)
                .map(|(reason, _)| reason);
            if left.is_none() && !is_linked {
                let known = index.linked_test_names(&file);
                left = test_symbol::use_without_definition(target, names, &known);
            }
            if let Some(mut reason) = left {
                if !own {
                    let _ = write!(reason, " The file is {file}.");
                }
                return Err(RenameRefusal {
                    reason,
                    range: None,
                });
            }
        }
        Ok(())
    }
}
