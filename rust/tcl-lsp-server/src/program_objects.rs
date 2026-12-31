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

//! What the other files of the workspace say about the objects that one file
//! uses: the records of their classes, and what their procedures and methods
//! return.

use std::collections::HashMap;
use std::str::FromStr as _;
use std::sync::Arc;

use tcl_compiler::analyser::class_hierarchy::class_member_def;
use tcl_compiler::analyser::{AnalysisResult, ClassDef};
use tcl_compiler::object_types::ProgramObjects;
use tcl_lexer::Span;
use tcl_lsp_core::definition as core_definition;
use tcl_lsp_core::oo_words::NamedMember;
use tcl_lsp_core::rename_safety::ObjectHints;
use tcl_lsp_core::signature_help::may_name_a_member;
use tcl_lsp_core::workspace_index::{SourceOrder, WorkspaceIndex, WorkspaceSharedObject};
use tcl_lsp_db::FileObjects;
use tower_lsp_server::ls_types::{Location, Position, Uri};

use crate::{Backend, DocumentState, WorkspaceClassNames};

/// How many times a returned object may lead to a class that the file does not
/// name (`[[get] next]`).
const MAX_ROUNDS: usize = 4;

/// The records and procedures of other files that one file reaches.
struct Reached {
    /// The document, the class name and the record.
    classes: Vec<(String, String, Arc<ClassDef>)>,
    /// The document and the procedure name.
    procs: Vec<(String, String)>,
    /// The objects that linked documents leave in a variable or a command.
    objects: Vec<WorkspaceSharedObject>,
}

impl Reached {
    fn from(index: &WorkspaceIndex, uri: &str, text: &str, also: &[String]) -> Self {
        let lookup = index.foreign_class_lookup();
        let objects = lookup.objects_shared_with(uri, |object| text.contains(object.simple_name()));
        let also: Vec<String> = also
            .iter()
            .chain(objects.iter().map(|object| &object.class))
            .cloned()
            .collect();
        Self {
            classes: lookup
                .foreign_records(uri, &also)
                .into_iter()
                .map(|class| {
                    let record = Arc::clone(&class.record);
                    (class.uri.clone(), class.qualified_name.clone(), record)
                })
                .collect(),
            procs: lookup
                .object_procedures_called_by(uri)
                .into_iter()
                .map(|proc| (proc.uri.clone(), proc.qualified_name.clone()))
                .collect(),
            objects: objects.into_iter().cloned().collect(),
        }
    }
}

impl Backend {
    /// The analysis of `source` that also knows the classes and objects of the
    /// other files.
    pub(crate) async fn analysis_in_program(
        &self,
        uri: &Uri,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Arc<AnalysisResult> {
        let classes = WorkspaceClassNames::of(&*self.workspace_index.read().await);
        let program = self.program_objects(uri, None).await;
        self.analyse_with_workspace_classes(uri, source, dialect, &classes, program)
            .await
    }

    /// [`Self::analysis_in_program`] where the word at `pos` can name a member
    /// of a class. Another word needs no object of another file.
    pub(crate) async fn analysis_for_member(
        &self,
        uri: &Uri,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        pos: Position,
    ) -> Arc<AnalysisResult> {
        let word = tcl_lsp_core::rename::word_prepare_at(source, pos.line, pos.character);
        let (classes, may_be_member) = {
            let index = self.workspace_index.read().await;
            let may_be_member = word.is_none_or(|word| {
                let name = word.placeholder.rsplit("::").next().unwrap_or_default();
                index.names_a_member(name)
            });
            (WorkspaceClassNames::of(&index), may_be_member)
        };
        let program = if may_be_member {
            self.program_objects(uri, None).await
        } else {
            Arc::default()
        };
        self.analyse_with_workspace_classes(uri, source, dialect, &classes, program)
            .await
    }

    /// `analysis` of `doc`, or, when the file uses classes or objects of other
    /// files, the one that knows them too.
    pub(crate) async fn analysis_with_objects(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: Arc<AnalysisResult>,
    ) -> Arc<AnalysisResult> {
        let program = self.program_objects(uri, None).await;
        if program.classes.is_empty()
            && program.returns_object.is_empty()
            && program.variables.is_empty()
            && program.commands.is_empty()
        {
            return analysis;
        }
        let classes = WorkspaceClassNames::of(&*self.workspace_index.read().await);
        let dialect = tcl_lsp_core::profile_for_dialect(&doc.dialect);
        self.analyse_with_workspace_classes(uri, &doc.text, dialect, &classes, program)
            .await
    }

    /// What the other files say about the objects `uri` uses, from `index` or
    /// from the live index.
    pub(crate) async fn program_objects(
        &self,
        uri: &Uri,
        index: Option<&WorkspaceIndex>,
    ) -> Arc<ProgramObjects> {
        let Some(text) = self.read_document(uri).await.map(|doc| doc.text) else {
            return Arc::default();
        };
        let mut sources: HashMap<String, Arc<FileObjects>> = HashMap::new();
        let mut also: Vec<String> = Vec::new();
        let mut program = ProgramObjects::default();
        for _ in 0..MAX_ROUNDS {
            let reached = if let Some(index) = index {
                Reached::from(index, uri.as_str(), &text, &also)
            } else {
                Reached::from(
                    &*self.workspace_index.read().await,
                    uri.as_str(),
                    &text,
                    &also,
                )
            };
            let holders = reached.classes.iter().map(|(holder, ..)| holder);
            for holder in holders.chain(reached.procs.iter().map(|(holder, _)| holder)) {
                if !sources.contains_key(holder)
                    && let Some(source) = self.object_source(holder).await
                {
                    sources.insert(holder.clone(), source);
                }
            }
            program = joined(&reached, &sources);
            let before = also.len();
            let returned = program.returns_object.values().cloned();
            let made =
                program
                    .method_returns
                    .values()
                    .flatten()
                    .filter_map(|object| match object {
                        tcl_compiler::object_types::ReturnedObject::Instance(class) => {
                            Some(class.clone())
                        }
                        _ => None,
                    });
            also.extend(
                returned
                    .chain(made)
                    .filter(|class| !program.classes.contains_key(class)),
            );
            also.sort_unstable();
            also.dedup();
            if also.len() == before {
                break;
            }
        }
        Arc::new(program)
    }

    /// Where the member that `next` or `nextto` at the cursor runs is written.
    pub(crate) async fn next_member_definition(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        pos: Position,
    ) -> Vec<Location> {
        let dialect = tcl_lsp_core::profile_for_dialect(&doc.dialect);
        let (line, character) = (pos.line, pos.character);
        if !core_definition::is_next_chain_word(&doc.text, line, character, dialect) {
            return Vec::new();
        }
        let analysis = self.analysis_in_program(uri, &doc.text, dialect).await;
        let Some((class_q, member)) =
            core_definition::next_member_at(&doc.text, line, character, &analysis)
        else {
            return Vec::new();
        };
        self.declaration_in_program(&class_q, |analysis| {
            class_member_def(analysis.all_classes.get(&class_q)?, &member)
                .map(|method| method.name_span)
        })
        .await
    }

    /// Where the constructor that `C new` at the cursor runs is written, or
    /// the property that an option there names.
    pub(crate) async fn named_member_definition(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> Vec<Location> {
        let (line, character) = (pos.line, pos.character);
        let registry = self.registry_for_document(uri, &doc.dialect).await;
        if !may_name_a_member(&doc.text, line, character, analysis, &registry) {
            return Vec::new();
        }
        let dialect = tcl_lsp_core::profile_for_dialect(&doc.dialect);
        let analysis = self.analysis_in_program(uri, &doc.text, dialect).await;
        let Some(member) = NamedMember::at(&doc.text, line, character, &analysis) else {
            return Vec::new();
        };
        self.declaration_in_program(member.class(), |analysis| member.declared_in(analysis))
            .await
    }

    /// The first place that `declared_in` finds in a file that defines
    /// `class_q`.
    async fn declaration_in_program(
        &self,
        class_q: &str,
        declared_in: impl Fn(&AnalysisResult) -> Option<Span>,
    ) -> Vec<Location> {
        let holders: Vec<String> = {
            let index = self.workspace_index.read().await;
            let classes = index.class_definitions_qualified(class_q, "");
            classes.into_iter().map(|class| class.uri.clone()).collect()
        };
        for holder in holders {
            if let Ok(uri) = Uri::from_str(&holder)
                && let Some((_, analysis)) = self.object_analysis(&uri).await
                && let Some(span) = declared_in(&analysis)
            {
                return self.resolve_target_locations(vec![(holder, span)]).await;
            }
        }
        Vec::new()
    }

    /// What the files `uris` that others link to do with objects.
    pub(crate) async fn object_hints(&self, index: &WorkspaceIndex, uris: &[String]) -> Hints {
        let order = index.source_order();
        let mut by_uri = HashMap::new();
        for uri in uris {
            if order.component(uri).is_some()
                && let Some(source) = self.object_source(uri).await
            {
                by_uri.insert(uri.clone(), source);
            }
        }
        Hints { order, by_uri }
    }

    async fn object_source(&self, uri: &str) -> Option<Arc<FileObjects>> {
        let uri = Uri::from_str(uri).ok()?;
        let file = self.db_files.lock().await.get(&uri).copied();
        if let Some(file) = file {
            let config = self.resolved_db_config(&uri).await;
            let snapshot = self.db.snapshot("object_source").await;
            let read = crate::rt::spawn_blocking(move || {
                salsa::Cancelled::catch(|| tcl_lsp_db::file_objects(&*snapshot, file, config)).ok()
            });
            if let Ok(Some(objects)) = read.await {
                return Some(objects);
            }
        }
        let (text, analysis) = self.object_analysis(&uri).await?;
        crate::rt::spawn_blocking(move || Arc::new(FileObjects::of(text, &analysis)))
            .await
            .ok()
    }

    async fn object_analysis(&self, uri: &Uri) -> Option<(Arc<str>, Arc<AnalysisResult>)> {
        let doc = self.read_document(uri).await?;
        let analysis = self
            .analysis_for(uri, doc.text.clone(), doc.dialect.clone())
            .await;
        Some((doc.text, analysis))
    }
}

/// What each file of a rename does with objects.
pub(crate) struct Hints {
    order: Arc<SourceOrder>,
    by_uri: HashMap<String, Arc<FileObjects>>,
}

impl Hints {
    /// The hints of the other files that `source` links to `uri`.
    pub(crate) fn of_files_linked_to(&self, uri: &str) -> Vec<&ObjectHints> {
        let linked = self.order.component(uri).unwrap_or_default();
        linked
            .iter()
            .filter(|other| *other != uri)
            .filter_map(|other| self.by_uri.get(other))
            .map(|source| &source.hints)
            .collect()
    }
}

fn joined(reached: &Reached, sources: &HashMap<String, Arc<FileObjects>>) -> ProgramObjects {
    let mut program = ProgramObjects::default();
    for object in &reached.objects {
        let (name, class) = (object.name.clone(), object.class.clone());
        match &object.variable_in {
            Some(namespace) => {
                program.variables.insert((namespace.clone(), name, class));
            }
            None => {
                program.commands.insert((name, class));
            }
        }
    }
    for (holder, name, record) in &reached.classes {
        let mut record = Arc::clone(record);
        if let Some(source) = sources.get(holder) {
            // `constructor {args} {}` takes the constructor away, which only
            // the text of that file shows.
            if record
                .constructors
                .iter()
                .any(|constructor| is_blank(&source.text, constructor.body_span))
            {
                Arc::make_mut(&mut record).constructors.clear();
            }
            for method in source.records.object_methods_filed_under(name) {
                let known = program.class_object_methods.entry(name.clone());
                let known = known.or_default();
                if !known.contains(method) {
                    known.push(method.clone());
                }
            }
            let prefix = format!("{name}::");
            let returns = &source.records.object_handle_facts.method_returns;
            program.method_returns.extend(
                returns
                    .iter()
                    .filter(|(key, _)| key.starts_with(&prefix))
                    .map(|(key, objects)| (key.clone(), objects.clone())),
            );
        }
        let records = program.classes.entry(name.clone()).or_default();
        if !records.contains(&record) {
            records.push(record);
        }
    }
    for source in sources.values() {
        let computed = &source.records.object_handle_facts.computed_commands;
        program.computed_commands.extend(computed.iter().cloned());
    }
    for (holder, name) in &reached.procs {
        let class = sources
            .get(holder)
            .and_then(|source| source.records.object_handle_facts.returns_object.get(name));
        if let Some(class) = class {
            program.returns_object.insert(name.clone(), class.clone());
        }
    }
    program
}

fn is_blank(text: &str, body: tcl_lexer::Span) -> bool {
    tcl_compiler::analyser::class_hierarchy::is_empty_method_body(text, body)
}
