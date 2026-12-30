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

//! References and rename of an instance variable or a property that several
//! files name (`tcl_lsp_core::shared_names`).

use std::collections::HashMap;
use std::str::FromStr as _;
use std::sync::Arc;

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::analyser::class_hierarchy::ClassHierarchy;
use tcl_lexer::Span;
use tcl_lsp_core::rename as core_rename;
use tcl_lsp_core::rename_safety::RenameRefusal;
use tcl_lsp_core::shared_names::{self, SharedKind, SharedName, SharedPlaces};
use tcl_lsp_core::workspace_index::WorkspaceIndex;
use tower_lsp_server::ls_types::{Location, Position, TextEdit, Uri};

use crate::{Backend, DocumentState, WorkspaceClassNames, lift_lsp_range, merge_span_edits};

/// The files and classes of the workspace, read from the index at one time.
struct Workspace<'a> {
    uris: Vec<String>,
    hierarchy: Arc<ClassHierarchy>,
    class_names: WorkspaceClassNames,
    /// The settled index of a rename. References read the live one.
    index: Option<&'a WorkspaceIndex>,
}

impl<'a> Workspace<'a> {
    fn of(index: &WorkspaceIndex, settled: Option<&'a WorkspaceIndex>) -> Self {
        Self {
            uris: index.document_uris(),
            hierarchy: index.program_hierarchy(),
            class_names: WorkspaceClassNames::of(index),
            index: settled,
        }
    }

    /// The classes among `candidates` that can share an object with `seed`,
    /// directly or through each other.
    fn sharing(&self, seed: &str, candidates: &[String]) -> Vec<String> {
        let lines: Vec<Vec<String>> = self
            .hierarchy
            .classes
            .keys()
            .map(|class| self.hierarchy.mro_or_self(class))
            .collect();
        let mut found = vec![seed.to_owned()];
        let mut next = 0;
        while let Some(known) = found.get(next).cloned() {
            next += 1;
            for candidate in candidates {
                let together = || {
                    lines
                        .iter()
                        .any(|line| line.contains(&known) && line.contains(candidate))
                };
                if !found.contains(candidate) && together() {
                    found.push(candidate.clone());
                }
            }
        }
        found
    }
}

/// One file that writes the name.
struct File {
    uri: Uri,
    doc: DocumentState,
    analysis: Arc<AnalysisResult>,
}

impl File {
    fn profile(&self) -> &'static tcl_dialect::DialectProfile {
        tcl_lsp_core::profile_for_dialect(&self.doc.dialect)
    }

    fn classes_with(&self, name: &str) -> Vec<String> {
        shared_names::classes_with(&self.doc.text, self.profile(), &self.analysis, name)
    }

    fn places(&self, shared: &SharedName, classes: &[String]) -> SharedPlaces {
        shared_names::places(
            &self.doc.text,
            self.profile(),
            &self.analysis,
            shared,
            classes,
        )
    }

    /// The declaration of a property.
    fn declaration(&self, shared: &SharedName) -> Option<Span> {
        let class = self.analysis.all_classes.get(&shared.class_q)?;
        (shared.kind == SharedKind::Property)
            .then(|| class.properties.get(&shared.name))?
            .map(|property| property.name_span)
    }

    fn line_of(&self, span: Span) -> u32 {
        let position = self
            .doc
            .line_index
            .position_at_utf16(span.start(), &self.doc.text);
        position.line + 1
    }
}

/// The files that write one shared name.
struct Shared {
    name: SharedName,
    classes: Vec<String>,
    files: Vec<File>,
}

impl Backend {
    /// The places in the other files that name the instance variable or the
    /// property at the cursor, and those of this file that only the other
    /// files explain.
    pub(crate) async fn shared_name_references(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
        include_declaration: bool,
    ) -> Vec<Location> {
        if !may_be_shared(doc, analysis, pos) {
            return Vec::new();
        }
        let workspace = Workspace::of(&*self.workspace_index.read().await, None);
        let Some(shared) = self.shared_name(uri, doc, pos, &workspace).await else {
            return Vec::new();
        };
        let mut locations = Vec::new();
        for file in &shared.files {
            let declaration = file.declaration(&shared.name);
            for span in file.places(&shared.name, &shared.classes).spans {
                if !include_declaration && Some(span) == declaration {
                    continue;
                }
                locations.push(Location {
                    uri: file.uri.clone(),
                    range: crate::lift_span(&file.doc.text, &file.doc.line_index, span),
                });
            }
        }
        locations
    }

    /// The rename of the instance variable or property at the cursor when
    /// another file names it too. `Ok(None)` leaves it to the rename within
    /// this file, whose edits are `local`.
    pub(crate) async fn shared_name_rename(
        &self,
        (uri, doc, analysis): (&Uri, &DocumentState, &AnalysisResult),
        pos: Position,
        new_name: &str,
        index: &WorkspaceIndex,
        local: &[core_rename::TextEdit],
    ) -> Result<Option<HashMap<Uri, Vec<TextEdit>>>, RenameRefusal> {
        if !core_rename::is_safe_symbol_name(new_name) || !may_be_shared(doc, analysis, pos) {
            return Ok(None);
        }
        let workspace = Workspace::of(index, Some(index));
        let Some(shared) = self.shared_name(uri, doc, pos, &workspace).await else {
            return Ok(None);
        };
        let name = &shared.name.name;
        let places: Vec<(&File, SharedPlaces)> = shared
            .files
            .iter()
            .map(|file| (file, file.places(&shared.name, &shared.classes)))
            .collect();
        let refused = |file: &File, span: Span, reason: &str| RenameRefusal {
            reason: format!(
                "cannot rename `{name}`: line {} of {}: {reason}",
                file.line_of(span),
                file.uri.as_str()
            ),
            range: None,
        };
        for (file, places) in &places {
            if let Some((span, reason)) = &places.unclear {
                return Err(refused(file, *span, reason));
            }
        }
        let elsewhere = places
            .iter()
            .any(|(file, places)| file.uri != *uri && !places.spans.is_empty());
        let is_variable = shared.name.kind == SharedKind::Variable;
        if !elsewhere || (is_variable && local.is_empty()) {
            return Ok(None);
        }
        self.new_name_is_free(&shared, new_name, &workspace, &refused)
            .await?;
        let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
        changes.insert(
            uri.clone(),
            local
                .iter()
                .map(|edit| TextEdit {
                    range: lift_lsp_range(edit.range),
                    new_text: edit.new_text.clone(),
                })
                .collect(),
        );
        for (file, places) in places {
            let bucket = changes.entry(file.uri.clone()).or_default();
            if !is_variable {
                let (index, text) = (&file.doc.line_index, &file.doc.text);
                merge_span_edits(bucket, places.spans, index, text, new_name);
                continue;
            }
            for edit in core_rename::variable_word_edits(
                &file.doc.text,
                file.profile(),
                &places.spans,
                new_name,
            ) {
                let range = lift_lsp_range(edit.range);
                if !bucket.iter().any(|known| known.range == range) {
                    let new_text = edit.new_text;
                    bucket.push(TextEdit { range, new_text });
                }
            }
        }
        changes.retain(|_, edits| !edits.is_empty());
        Ok(Some(changes))
    }

    /// Refuse to rename a method of one object that another file uses.
    pub(crate) async fn object_method_is_local(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
        index: &WorkspaceIndex,
    ) -> Result<(), RenameRefusal> {
        let Some(method) =
            shared_names::object_method_at(&doc.text, analysis, pos.line, pos.character)
        else {
            return Ok(());
        };
        let order = index.source_order();
        let linked = order.component(uri.as_str()).unwrap_or_default();
        let workspace = Workspace::of(index, Some(index));
        for file in self.files_writing(&method.name, &workspace).await {
            let is_reached =
                method.is_class || linked.iter().any(|other| other == file.uri.as_str());
            if file.uri == *uri || !is_reached {
                continue;
            }
            let found = shared_names::use_of_object_method(
                &file.doc.text,
                file.profile(),
                &file.analysis,
                &method,
            );
            if let Some(span) = found {
                return Err(RenameRefusal {
                    reason: format!(
                        "cannot rename `{}`: line {} of {} names this method of the object `{}` \
                         too, and a rename does not change it there.",
                        method.name,
                        file.line_of(span),
                        file.uri.as_str(),
                        method.object,
                    ),
                    range: None,
                });
            }
        }
        Ok(())
    }

    /// Refuse a new name that the same objects already use.
    async fn new_name_is_free(
        &self,
        shared: &Shared,
        new_name: &str,
        workspace: &Workspace<'_>,
        refused: &impl Fn(&File, Span, &str) -> RenameRefusal,
    ) -> Result<(), RenameRefusal> {
        let name = SharedName {
            name: new_name.to_owned(),
            ..shared.name.clone()
        };
        for file in self.files_writing(new_name, workspace).await {
            let candidates = file.classes_with(new_name);
            for class_q in workspace.sharing(&name.class_q, &candidates) {
                let of_class = SharedName {
                    class_q: class_q.clone(),
                    ..name.clone()
                };
                let places = file.places(&of_class, &[class_q]);
                if let Some(span) = places.spans.first() {
                    let reason = format!("`{new_name}` is a name of the same objects already.");
                    return Err(refused(&file, *span, &reason));
                }
            }
        }
        Ok(())
    }

    async fn shared_name(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        pos: Position,
        workspace: &Workspace<'_>,
    ) -> Option<Shared> {
        let here = self.file(uri.clone(), doc.clone(), workspace).await;
        let name = shared_names::shared_name_at(
            &doc.text,
            here.profile(),
            &here.analysis,
            pos.line,
            pos.character,
        )?;
        let files = self.files_writing(&name.name, workspace).await;
        let candidates: Vec<String> = files
            .iter()
            .flat_map(|file| file.classes_with(&name.name))
            .collect();
        let classes = workspace.sharing(&name.class_q, &candidates);
        Some(Shared {
            name,
            classes,
            files,
        })
    }

    async fn files_writing(&self, name: &str, workspace: &Workspace<'_>) -> Vec<File> {
        let mut files = Vec::new();
        for uri in &workspace.uris {
            let Ok(uri) = Uri::from_str(uri) else {
                continue;
            };
            if let Some(doc) = self.read_document(&uri).await
                && doc.text.contains(name)
            {
                files.push(self.file(uri, doc, workspace).await);
            }
        }
        files
    }

    async fn file(&self, uri: Uri, doc: DocumentState, workspace: &Workspace<'_>) -> File {
        let dialect = tcl_lsp_core::profile_for_dialect(&doc.dialect);
        let program = self.program_objects(&uri, workspace.index).await;
        let names = &workspace.class_names;
        let analysis = self
            .analyse_with_workspace_classes(&uri, &doc.text, dialect, names, program)
            .await;
        File { uri, doc, analysis }
    }
}

/// Whether the cursor can be on an instance variable or a property: only a file
/// with a class names the one, and only an option or a class the other.
fn may_be_shared(doc: &DocumentState, analysis: &AnalysisResult, pos: Position) -> bool {
    if !analysis.class_body_spans.is_empty() {
        return true;
    }
    let Some(word) = core_rename::word_prepare_at(&doc.text, pos.line, pos.character) else {
        return false;
    };
    let option = format!("-{}", word.placeholder.trim_start_matches('-'));
    let mut lines = doc.text.lines().skip(pos.line as usize);
    lines.next().is_some_and(|line| line.contains(&option))
}
