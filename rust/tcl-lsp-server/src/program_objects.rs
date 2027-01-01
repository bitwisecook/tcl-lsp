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

use std::borrow::Cow;
use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
use std::str::FromStr as _;
use std::sync::Arc;

use tcl_compiler::analyser::class_hierarchy::class_member_def;
use tcl_compiler::analyser::{AnalysisResult, ClassDef};
use tcl_compiler::object_types::{ProgramObjects, ReturnedObject};
use tcl_lexer::Span;
use tcl_lsp_core::definition as core_definition;
use tcl_lsp_core::oo_words::NamedMember;
use tcl_lsp_core::rename_check::has_word;
use tcl_lsp_core::rename_safety::ObjectHints;
use tcl_lsp_core::signature_help::may_name_a_member;
use tcl_lsp_core::workspace_index::{
    ForeignClassLookup, SourceOrder, WorkspaceIndex, WorkspaceProc, WorkspaceSharedObject,
};
use tcl_lsp_db::FileObjects;
use tower_lsp_server::ls_types::{Location, Position, Uri};

use crate::{Backend, DocumentState, WorkspaceClassNames};

/// How many times a returned object may lead to a class that the file does not
/// name (`[[get] next]`).
const MAX_ROUNDS: usize = 4;

/// How many files a request analyses at the same time.
pub(crate) const MOST_READERS: usize = 4;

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
    fn from(
        (index, lookup): (&WorkspaceIndex, &ForeignClassLookup<'_>),
        (uri, doc): (&str, &DocumentState),
        also: &[String],
    ) -> Self {
        let text = &doc.text;
        let dialect = tcl_lsp_core::profile_for_dialect(&doc.dialect);
        let registry = tcl_lsp_core::registry_for_dialect_profile(dialect);
        let program = LazyCell::new(|| index.program_of(uri));
        // A script that replaces `set` does it for its own program only.
        let is_called = |proc: &WorkspaceProc| {
            let name = proc.qualified_name.trim_start_matches("::");
            name.contains("::")
                || registry.get(name).is_none()
                || (program.as_ref()).is_some_and(|program| index.in_program(program, &proc.uri))
        };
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
                .filter(|proc| is_called(proc))
                .map(|proc| (proc.uri.clone(), proc.qualified_name.clone()))
                .collect(),
            objects: objects.into_iter().cloned().collect(),
        }
    }

    /// The files that these records and procedures are of.
    fn holders(&self) -> impl Iterator<Item = &String> {
        let classes = self.classes.iter().map(|(holder, ..)| holder);
        classes.chain(self.procs.iter().map(|(holder, _)| holder))
    }
}

/// `text`, and once more without escapes when it has some, to look for a name.
pub(crate) fn with_escapes_read(text: &str) -> Cow<'_, str> {
    if text.contains('\\') {
        format!("{text}\n{}", tcl_lexer::backslash_subst(text)).into()
    } else {
        text.into()
    }
}

/// The names that stand in the text of a file, and what it reaches in others.
struct Reaching {
    text: String,
    /// The hashes of the words in `text`, because a class can have a hundred
    /// names to look for.
    words: HashSet<u64>,
    reached: Reached,
}

/// The parts of `text` between the characters that no plain name has.
fn plain_words(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|c: char| !(c.is_alphanumeric() || c == '_'));
    words.filter(|word| !word.is_empty())
}

fn hash_of(word: &str) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one(word)
}

impl Reaching {
    fn new(text: &str, reached: Reached) -> Self {
        let text = with_escapes_read(text).into_owned();
        let words = plain_words(&text).map(hash_of).collect();
        Self {
            text,
            words,
            reached,
        }
    }

    /// Whether `name` is a word of the text.
    fn writes(&self, name: &str) -> bool {
        plain_words(name).all(|word| self.words.contains(&hash_of(word)))
            && has_word(&self.text, name)
    }

    /// Whether the file can name one of `classes`: `library` alone is only the
    /// class `::practcl::library` where the namespace is entered or imported
    /// from.
    fn may_name_one_of(&self, classes: &[String]) -> bool {
        let mut reached = self.reached.classes.iter();
        reached.any(|(_, class, _)| classes.contains(class))
            || classes.iter().any(|class| {
                let names = class.rsplit("::").filter(|name| !name.is_empty());
                names.take(2).all(|name| self.writes(name))
            })
    }
}

/// Adds to `leading` the classes with a method that returns an object of one of
/// them, and returns these.
fn classes_that_lead_to(
    leading: &mut HashSet<String>,
    sources: &HashMap<String, Arc<FileObjects>>,
) -> Vec<String> {
    let mut added = Vec::new();
    loop {
        let before = added.len();
        for source in sources.values() {
            for (method, objects) in &source.records.object_handle_facts.method_returns {
                let leads = objects.iter().any(
                    |object| matches!(object, ReturnedObject::Instance(class) if leading.contains(class)),
                );
                if leads
                    && let Some((class, _)) = method.rsplit_once("::")
                    && leading.insert(class.to_owned())
                {
                    added.push(class.to_owned());
                }
            }
        }
        if added.len() == before {
            return added;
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
        let Some(doc) = self.read_document(uri).await else {
            return Arc::default();
        };
        let doc = (uri.as_str(), &doc);
        let mut sources: HashMap<String, Arc<FileObjects>> = HashMap::new();
        let mut also: Vec<String> = Vec::new();
        let mut program = ProgramObjects::default();
        for _ in 0..MAX_ROUNDS {
            let reached = if let Some(index) = index {
                Reached::from((index, &index.foreign_class_lookup()), doc, &also)
            } else {
                let index = self.workspace_index.read().await;
                Reached::from((&index, &index.foreign_class_lookup()), doc, &also)
            };
            for holder in reached.holders() {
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
                        ReturnedObject::Instance(class) => Some(class.clone()),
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

    /// The files of `uris` that a rename of a member of the classes `family`
    /// can change or break: they write one of the names, or get an object of
    /// the family from another file.
    pub(crate) async fn files_that_may_use_a_member(
        &self,
        index: &WorkspaceIndex,
        uris: Vec<String>,
        (family, family_uris): (&[String], &[String]),
        members: &[&str],
    ) -> Vec<String> {
        let lookup = index.foreign_class_lookup();
        let mut files: BTreeMap<String, Reaching> = BTreeMap::new();
        for uri in index.document_uris().iter().chain(&uris) {
            if let Ok(parsed) = Uri::from_str(uri)
                && let Some(doc) = self.read_document(&parsed).await
            {
                let reached = Reached::from((index, &lookup), (uri, &doc), &[]);
                files.insert(uri.clone(), Reaching::new(&doc.text, reached));
            }
        }
        let mut sources: HashMap<String, Arc<FileObjects>> = HashMap::new();
        let mut leading: HashSet<String> = family.iter().cloned().collect();
        let mut added = family.to_vec();
        let mut named: HashSet<String> = family_uris.iter().cloned().collect();
        while !added.is_empty() {
            let naming = files
                .iter()
                .filter(|(_, file)| file.may_name_one_of(&added));
            named.extend(naming.map(|(uri, _)| uri.clone()));
            let unread = named.iter().filter(|uri| !sources.contains_key(*uri));
            let read = self.object_sources(unread).await;
            sources.extend(read);
            added = classes_that_lead_to(&mut leading, &sources);
        }
        let gets_an_object = |reached: &Reached| {
            let mut objects = reached.objects.iter().map(|object| &object.class);
            let mut returned = reached.procs.iter().filter_map(|(holder, name)| {
                let facts = &sources.get(holder)?.records.object_handle_facts;
                facts.returns_object.get(name)
            });
            objects.any(|class| leading.contains(class))
                || returned.any(|class| leading.contains(class))
        };
        uris.into_iter()
            .filter(|uri| {
                named.contains(uri)
                    || files.get(uri).is_some_and(|file| {
                        members.iter().any(|name| file.writes(name))
                            || gets_an_object(&file.reached)
                    })
            })
            .collect()
    }

    /// What the files that `uris` are linked to do with objects.
    pub(crate) async fn object_hints(&self, index: &WorkspaceIndex, uris: &[String]) -> Hints {
        let order = index.source_order();
        let linked: BTreeSet<&String> = uris
            .iter()
            .filter_map(|uri| order.component(uri))
            .flatten()
            .collect();
        let by_uri = self.object_sources(linked).await;
        Hints { order, by_uri }
    }

    /// Analyses `uris` at the same time, for the checks that then ask for one
    /// after the other.
    pub(crate) async fn analyse_together(
        &self,
        uris: impl Iterator<Item = Uri>,
        classes: &WorkspaceClassNames,
        index: &WorkspaceIndex,
    ) {
        let analyses = uris.map(|uri| async move {
            if let Some(doc) = self.read_document(&uri).await {
                let dialect = tcl_lsp_core::profile_for_dialect(&doc.dialect);
                let program = self.program_objects(&uri, Some(index)).await;
                self.analyse_with_workspace_classes(&uri, &doc.text, dialect, classes, program)
                    .await;
            }
        });
        futures_util::future::join_all(analyses).await;
    }

    /// [`Self::object_source`] of several files, some at the same time.
    async fn object_sources(
        &self,
        uris: impl IntoIterator<Item = &String>,
    ) -> HashMap<String, Arc<FileObjects>> {
        let read = uris.into_iter().map(|uri| {
            let (server, uri) = (self.clone(), uri.clone());
            async move { Some((server.object_source(&uri).await?, uri)) }
        });
        let concurrency = crate::rt::available_parallelism().min(MOST_READERS);
        let sources = crate::run_bounded(read.collect(), concurrency).await;
        sources
            .into_iter()
            .map(|(source, uri)| (uri, source))
            .collect()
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
