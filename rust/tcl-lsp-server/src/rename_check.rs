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

//! The last check of a rename, over every file that writes the old or the new
//! name ([`tcl_lsp_core::rename_check`]).

use std::collections::{HashMap, HashSet};
use std::str::FromStr as _;
use std::sync::Arc;

use tcl_compiler::alias::is_unresolved_handler;
use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::naming::key_tail;
use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
use tcl_lexer::{LexerConfig, Span};
use tcl_lsp_core::definition::LspRange;
use tcl_lsp_core::package_resolver::PackageResolver;
use tcl_lsp_core::rename_check::{self, Renamed, RenamedDocument, has_a_pattern_for_one, has_word};
use tcl_lsp_core::rename_safety::RenameRefusal;
use tcl_lsp_core::source_graph::RunPoint;
use tcl_lsp_core::workspace_index::WorkspaceIndex;
use tcl_registry::definer::TclOoDefinitionSide;
use tcl_registry::hooks::AnalyserHookId;
use tcl_registry::{ArgRole, CommandRegistry, Traits};
use tower_lsp_server::jsonrpc;
use tower_lsp_server::ls_types::{Range, RenameParams, TextEdit, Uri, WorkspaceEdit};

use crate::package_navigation::Navigation;
use crate::program_objects::MOST_READERS;
use crate::request_stop::{Stop, Why};
use crate::rt::Instant;
use crate::{
    Backend, DocumentState, OpenFacts, WorkspaceClassNames, rename_refusal_error,
    workspace_changed_error,
};

/// How often a long rename looks for an edit.
const EDIT_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// How long a rename waits for the end of the edits before it gives up.
const LONGEST_PAUSE: std::time::Duration = std::time::Duration::from_secs(30);

/// How long a rename may take once the workspace is read.
const LONGEST_RENAME: std::time::Duration = std::time::Duration::from_secs(120);

struct AbortOnDrop(crate::rt::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct File {
    uri: Uri,
    doc: DocumentState,
    analysis: Arc<AnalysisResult>,
}

fn range_of(range: Range) -> LspRange {
    LspRange {
        start_line: range.start.line,
        start_character: range.start.character,
        end_line: range.end.line,
        end_character: range.end.character,
    }
}

/// Whether `text` seems to define what runs for an unknown command or for an
/// empty command name.
fn runs_unresolved(text: &str, registry: &CommandRegistry) -> bool {
    let mut before = "";
    text.split_whitespace().any(|word| {
        let command = std::mem::replace(&mut before, word).trim_start_matches('{');
        let installs = || {
            registry
                .get(command)
                .and_then(|spec| spec.resolve_subcommand(word))
                .is_some_and(|sub| sub.analyser_hook == Some(AnalyserHookId::NamespaceUnknown))
        };
        let defines = || {
            let named = registry.arg_indices_for_role(command, &[word, "", ""], ArgRole::Name);
            named.contains(&0)
        };
        let name = if matches!(word, "{}" | "\"\"") {
            ""
        } else {
            word
        };
        is_unresolved_handler(registry, name) && defines() || installs()
    })
}

/// Whether `text` seems to use a class whose name it computes: it defines
/// classes, creates objects (`$class new`) or asks about them.
fn uses_a_computed_class(text: &str, registry: &CommandRegistry) -> bool {
    let is_edge = |c: char| matches!(c, '{' | '}' | '[' | ']' | '"' | ';');
    let words: Vec<&str> = text.split_whitespace().collect();
    (0..words.len()).any(|at| {
        let head = words[at].trim_start_matches(is_edge);
        let next = words
            .get(at + 1)
            .map_or("", |word| word.trim_matches(is_edge));
        if head.starts_with('$') {
            return registry.is_manufacturer_method(next);
        }
        let Some(spec) = registry.get(head) else {
            return false;
        };
        let defines = spec.analyser_hook.and_then(TclOoDefinitionSide::for_hook);
        if defines.is_some() || spec.traits.contains(Traits::IS_OO_METACLASS) {
            return true;
        }
        let args: Vec<&str> = words[at + 1..]
            .iter()
            .take(5)
            .map(|word| word.trim_matches(is_edge))
            .collect();
        (1..=args.len()).any(|count| {
            [ArgRole::CommandName, ArgRole::CommandNameProbe]
                .iter()
                .flat_map(|role| registry.arg_indices_for_role(head, &args[..count], *role))
                .any(|index| args.get(index).is_some_and(|word| word.starts_with('$')))
        })
    })
}

/// Whether `text` seems to ask for the names of methods.
fn lists_methods(text: &str, registry: &CommandRegistry) -> bool {
    let is_edge = |c: char| matches!(c, '{' | '}' | '[' | ']' | '"' | ';');
    let words: Vec<&str> = text
        .split_whitespace()
        .filter_map(|word| word.trim_matches(is_edge).rsplit(is_edge).next())
        .filter(|word| *word != "\\")
        .collect();
    words
        .windows(3)
        .any(|call| registry.lists_member_names(call[0], &call[1..]))
}

/// Whether a file with `text` can use what is renamed or its new name.
fn may_see_the_rename(
    text: &str,
    old: &Renamed,
    new_name: &str,
    registry: &CommandRegistry,
) -> bool {
    has_word(text, &old.name)
        || has_word(text, new_name)
        || has_a_pattern_for_one(text, &old.name, new_name)
        || old.changes_export && lists_methods(text, registry)
        || old.command.is_none() && runs_unresolved(text, registry)
        || old.is_class && uses_a_computed_class(text, registry)
}

impl File {
    fn renamed(&self, changes: &HashMap<Uri, Vec<TextEdit>>) -> RenamedDocument<'_> {
        let edits = changes.get(&self.uri).map_or(&[][..], Vec::as_slice);
        let mut edits: Vec<_> = edits.iter().map(|edit| edit.range).collect();
        // The first one decides what the rename is about.
        edits.sort_unstable_by_key(|range| (range.start, range.end));
        RenamedDocument {
            uri: self.uri.as_str(),
            source: &self.doc.text,
            dialect: tcl_lsp_core::profile_for_dialect(&self.doc.dialect),
            analysis: &self.analysis,
            edits: edits.into_iter().map(range_of).collect(),
        }
    }

    /// Where the file makes the renamed procedure or class, or a class with the
    /// renamed member. The analysis can know those of other files too, and
    /// `oo::define` makes none.
    fn definitions(&self, old: &Renamed) -> Vec<u32> {
        let named: Vec<(&str, Span)> = match &old.command {
            Some(command) => self
                .analysis
                .all_procs
                .get(command)
                .map(|procedure| (key_tail(command), procedure.name_span))
                .into_iter()
                .collect(),
            None => self
                .analysis
                .all_classes
                .iter()
                .filter(|(_, definition)| definition.creation_offset.is_some())
                .map(|(class, definition)| (key_tail(class), definition.name_span))
                .filter(|(class, _)| {
                    old.name == *class || old.named_by.iter().any(|name| name == class)
                })
                .collect(),
        };
        named
            .into_iter()
            .filter(|(name, at)| {
                let (from, to) = (at.start() as usize, at.end() as usize);
                let word = self.doc.text.get(from..to);
                word.is_some_and(|word| has_word(word, name))
            })
            .map(|(_, at)| at.start())
            .collect()
    }

    /// Whether the file has a definition that it always uses.
    fn is_self_contained(&self, old: &Renamed) -> bool {
        let definitions = self.definitions(old);
        definitions.into_iter().any(|at| self.always_runs(at))
    }

    /// Whether loading the file always runs the command with a word at `at`:
    /// no command decides about it, and none before it can end the script.
    fn always_runs(&self, at: u32) -> bool {
        let dialect = tcl_lsp_core::profile_for_dialect(&self.doc.dialect);
        let registry = tcl_lsp_core::registry_for_dialect_profile(dialect);
        let config = LexerConfig::for_profile(Some(dialect));
        let text: &str = &self.doc.text;
        let Some(before) = text.get(..at as usize) else {
            return false;
        };
        let mut starts = before.split(['\n', ';', '{', '[']).map(str::trim_start);
        let can_end = starts.any(|command| {
            let is_edge = |c: char| c.is_whitespace() || matches!(c, '}' | ']');
            let head = command.split(is_edge).next().unwrap_or_default();
            let start = command.as_ptr() as usize - text.as_ptr() as usize;
            let ends = registry
                .get(head)
                .is_some_and(|spec| spec.traits.contains(Traits::TERMINATES_BLOCK));
            ends && u32::try_from(start).is_ok_and(|start| {
                self.analysis
                    .innermost_definition_body_span(start)
                    .is_none()
            })
        });
        if can_end {
            return false;
        }
        let (mut script, mut base) = (text, 0);
        loop {
            let commands = segment_commands_with_offset_and_config(script, base, config);
            let holds = |span: Span| span.start() <= at && at < span.end();
            let Some(command) = commands.iter().find(|command| holds(command.span)) else {
                return false;
            };
            let words: Vec<&str> = command.texts.iter().map(String::as_str).collect();
            let [head, args @ ..] = words.as_slice() else {
                return false;
            };
            let Some(word) = command.argv.iter().position(|word| holds(word.span)) else {
                return false;
            };
            let bodies = registry.arg_indices_for_role(head, args, ArgRole::Body);
            if !bodies.iter().any(|body| body + 1 == word) {
                return true;
            }
            let is_namespace = registry
                .get(head)
                .and_then(|spec| spec.resolve_subcommand(args[0]))
                .is_some_and(|sub| sub.analyser_hook == Some(AnalyserHookId::NamespaceEval));
            let body = command.argv[word].span;
            let braced = text
                .get(body.start() as usize..body.end() as usize)
                .and_then(|body| body.strip_prefix('{')?.strip_suffix('}'));
            let (true, Some(inner)) = (is_namespace, braced) else {
                return false;
            };
            (script, base) = (inner, body.start() + 1);
        }
    }
}

fn error_of_a_stop(why: Why, new_name: &str) -> jsonrpc::Error {
    if why != Why::Late {
        return jsonrpc::Error::request_cancelled();
    }
    jsonrpc::Error {
        code: jsonrpc::ErrorCode::InvalidRequest,
        message: rename_check::too_many_uses(new_name).into(),
        data: None,
    }
}

impl Backend {
    pub(crate) async fn live_text(&self, uri: &Uri) -> Option<Arc<str>> {
        let docs = self.documents.lock("rename_text").await;
        docs.get(uri).map(|doc| Arc::clone(&doc.text))
    }

    /// The rename of a place in the text `asked`, made again when another file
    /// changes meanwhile.
    pub(crate) async fn settled_rename(
        &self,
        params: &RenameParams,
        asked: Option<Arc<str>>,
        stop: &Stop,
    ) -> jsonrpc::Result<Option<WorkspaceEdit>> {
        let uri = &params.text_document_position.text_document.uri;
        let mut last_end = None;
        // The edits are spans into live text, so none may move under them.
        for attempt in 1..=8 {
            let settled = tokio::select! {
                biased;
                why = stop.asked() => return Err(error_of_a_stop(why, &params.new_name)),
                settled = async {
                    if attempt == 1 {
                        self.index_files_changed_on_disk().await;
                    }
                    self.settle_call_sites().await;
                    self.settled_workspace_with(OpenFacts::ReadAgain).await
                } => settled,
            };
            let checking = Instant::now();
            let end = *last_end.get_or_insert(checking + LONGEST_RENAME);
            let watch = self.watch_for_a_stop(stop, settled.revisions.clone(), end);
            let edit = tokio::select! {
                biased;
                _ = stop.asked() => Ok(None),
                edit = self.rename_in(params, &settled.index, stop) => edit,
            };
            drop(watch);
            if self.live_text(uri).await != asked {
                break;
            }
            match stop.why() {
                Some(Why::Edit) => {
                    stop.forget_edit();
                    let took = checking.elapsed();
                    if self.edits_pause(EDIT_POLL * 4 * attempt).await
                        && Instant::now() + took < end
                        && self.live_text(uri).await == asked
                    {
                        continue;
                    }
                    break;
                }
                Some(why) => return Err(error_of_a_stop(why, &params.new_name)),
                None => {}
            }
            if !matches!(edit, Ok(Some(_))) && self.indexed_revisions().await == settled.revisions {
                return edit;
            }
            if self.edits_still_hold(&settled).await? {
                return edit;
            }
        }
        Err(workspace_changed_error())
    }

    /// Asks `stop` when the open files are no longer at `revisions`, and at
    /// `end`.
    fn watch_for_a_stop(
        &self,
        stop: &Stop,
        revisions: HashMap<Uri, u64>,
        end: Instant,
    ) -> AbortOnDrop {
        let (server, stop) = (self.clone(), stop.clone());
        AbortOnDrop(crate::rt::spawn(async move {
            while server.indexed_revisions().await == revisions {
                if Instant::now() > end {
                    return stop.ask(Why::Late);
                }
                crate::rt::sleep(EDIT_POLL).await;
            }
            stop.ask(Why::Edit);
        }))
    }

    /// Whether someone who types stops for `quiet`. To settle the workspace
    /// holds up edits, so another attempt isn't worth it before.
    async fn edits_pause(&self, quiet: std::time::Duration) -> bool {
        let begun = Instant::now();
        let (mut since, mut before) = (begun, self.indexed_revisions().await);
        while since.elapsed() < quiet {
            if begun.elapsed() > LONGEST_PAUSE {
                return false;
            }
            crate::rt::sleep(EDIT_POLL).await;
            let now = self.indexed_revisions().await;
            if now != before {
                (since, before) = (Instant::now(), now);
            }
        }
        true
    }

    /// The rename against one settled copy of the workspace index, or why it
    /// would change what the program does.
    pub(crate) async fn rename_in(
        &self,
        params: &RenameParams,
        index: &WorkspaceIndex,
        stop: &Stop,
    ) -> jsonrpc::Result<Option<WorkspaceEdit>> {
        let params = &self.at_the_definition(params).await;
        let uri = &params.text_document_position.text_document.uri;
        let edit = self.rename_edits_in(params, index, stop).await?;
        if edit.is_none()
            && let Some(refusal) = self.method_is_removed(params, index).await
        {
            return Err(rename_refusal_error(refusal, uri));
        }
        if let Some(changes) = edit.as_ref().and_then(|edit| edit.changes.as_ref())
            && let Some(refusal) = self
                .rename_leaves_a_fault(params, changes, index, stop)
                .await
        {
            return Err(rename_refusal_error(refusal, uri));
        }
        if let Some(changes) = edit.as_ref().and_then(|edit| edit.changes.as_ref())
            && !self.starts_at(params, changes, index).await
        {
            return Ok(None);
        }
        Ok(edit)
    }

    /// A rename that starts at a word of `namespace export` starts at the
    /// procedure instead, because only that finds the uses in other files.
    async fn at_the_definition(&self, params: &RenameParams) -> RenameParams {
        let mut params = params.clone();
        let place = &mut params.text_document_position;
        let uri = &place.text_document.uri;
        let Some(doc) = self.read_document(uri).await else {
            return params;
        };
        let analysis = self
            .analysis_for(uri, doc.text.clone(), doc.dialect.clone())
            .await;
        let place = &mut place.position;
        let offset = crate::offset_at(&doc.text, *place);
        let procedure = analysis
            .namespace_exports
            .iter()
            .find(|word| word.range.start() <= offset && offset <= word.range.end())
            .and_then(|word| {
                analysis
                    .all_procs
                    .get(&tcl_compiler::naming::qualify(&word.ns, &word.pattern))
            });
        if let Some(procedure) = procedure {
            // The last character stands in the name behind any namespace.
            let end = procedure.name_span.end().saturating_sub(1);
            let end = doc.line_index.position_at_utf16(end, &doc.text);
            place.line = end.line;
            place.character = end.character.get();
        }
        params
    }

    async fn starts_at(
        &self,
        params: &RenameParams,
        changes: &HashMap<Uri, Vec<TextEdit>>,
        index: &WorkspaceIndex,
    ) -> bool {
        let place = &params.text_document_position;
        let uri = &place.text_document.uri;
        let Some(doc) = self.read_document(uri).await else {
            return true;
        };
        let edits: Vec<LspRange> = changes
            .get(uri)
            .into_iter()
            .flatten()
            .map(|edit| range_of(edit.range))
            .collect();
        let position = (place.position.line, place.position.character);
        let dialect = tcl_lsp_core::profile_for_dialect(&doc.dialect);
        if rename_check::starts_at(&doc.text, dialect, &edits, position) {
            return true;
        }
        let analysis = self
            .analysis_for(uri, doc.text.clone(), doc.dialect.clone())
            .await;
        crate::runs_a_command(index, uri, &doc.text, &analysis, place.position)
    }

    /// Why nothing is there to rename, if the program takes the method away.
    async fn method_is_removed(
        &self,
        params: &RenameParams,
        index: &WorkspaceIndex,
    ) -> Option<RenameRefusal> {
        let place = &params.text_document_position;
        let doc = self.read_document(&place.text_document.uri).await?;
        let class_names = WorkspaceClassNames::of(index);
        let file = self
            .checked_file(&place.text_document.uri, doc, &class_names, index)
            .await;
        let position = (place.position.line, place.position.character);
        rename_check::removed_method(&file.renamed(&HashMap::new()), position, &params.new_name)
    }

    async fn rename_leaves_a_fault(
        &self,
        params: &RenameParams,
        changes: &HashMap<Uri, Vec<TextEdit>>,
        index: &WorkspaceIndex,
        stop: &Stop,
    ) -> Option<RenameRefusal> {
        let class_names = WorkspaceClassNames::of(index);
        let requested = &params.text_document_position.text_document.uri;
        let mut files = Vec::new();
        let mut others: Vec<&Uri> = changes.keys().filter(|uri| *uri != requested).collect();
        others.sort_unstable_by_key(|uri| uri.as_str());
        for uri in std::iter::once(requested).chain(others) {
            if let Some(doc) = self.read_document(uri).await {
                files.push(self.checked_file(uri, doc, &class_names, index).await);
            }
        }
        let old = {
            let documents: Vec<_> = files.iter().map(|file| file.renamed(changes)).collect();
            rename_check::renamed(&documents, &params.new_name)?
        };
        let linked = program_of(index, &[requested.as_str()]);
        let is_defined_here = files[0].is_self_contained(&old);
        // An unrelated script with a definition of its own.
        let is_separate = |file: &File| {
            is_defined_here && !linked.contains(file.uri.as_str()) && file.is_self_contained(&old)
        };
        files.retain(|file| !is_separate(file));
        let edited: Vec<&str> = files.iter().map(|file| file.uri.as_str()).collect();
        let program = program_of(index, &edited);
        let is_linked = |uri: &Uri, doc: &DocumentState| {
            program.contains(uri.as_str())
                || old.named_by.iter().any(|class| has_word(&doc.text, class))
        };
        // A script can use a class that it doesn't make: another file does.
        let makers: HashSet<&str> = match &old.command {
            Some(_) => HashSet::new(),
            None => index
                .class_definitions(&old.name, requested.as_str())
                .into_iter()
                .map(|class| class.uri.as_str())
                .collect(),
        };
        let registry = self
            .registry_for_document(&files[0].uri, &files[0].doc.dialect)
            .await;
        // A copy, because a writer that waits for the lock keeps readers out.
        let resolver = self.package_resolver.read().await.clone();
        let mut candidates = Vec::new();
        for uri in index.document_uris() {
            if stop.why().is_some() {
                return None;
            }
            let Ok(uri) = Uri::from_str(&uri) else {
                continue;
            };
            let is_near = program.contains(uri.as_str()) || makers.contains(uri.as_str());
            if !is_near && old.named_by.is_empty() || files.iter().any(|file| file.uri == uri) {
                continue;
            }
            if let Some(doc) = self.read_document(&uri).await
                && (is_near || is_linked(&uri, &doc))
                && may_see_the_rename(&doc.text, &old, &params.new_name, &registry)
            {
                candidates.push((uri, doc));
            }
        }
        for (at, (uri, doc)) in candidates.iter().enumerate() {
            if stop.why().is_some() {
                return None;
            }
            if at % MOST_READERS == 0 {
                let next = candidates[at..].iter().take(MOST_READERS);
                let next = next.map(|(uri, _)| uri.clone());
                self.analyse_together(next, &class_names, index).await;
            }
            let file = self
                .checked_file(uri, doc.clone(), &class_names, index)
                .await;
            let is_in_it = is_linked(uri, &file.doc) || !file.definitions(&old).is_empty();
            if !is_in_it || is_separate(&file) {
                continue;
            }
            let is_other = match &old.command {
                Some(command) => {
                    self.uses_another_release(
                        (command, &old.name),
                        &files[0],
                        params,
                        &file,
                        (index, &resolver),
                        stop,
                    )
                    .await
                }
                None => false,
            };
            if !is_other {
                files.push(file);
            }
        }
        let documents: Vec<_> = files.iter().map(|file| file.renamed(changes)).collect();
        rename_check::refusal_while(&documents, &params.new_name, &|| stop.why().is_none())
    }

    /// Whether every place in `file` that writes the name of `command` gets it
    /// from another release of the package than the renamed one.
    async fn uses_another_release(
        &self,
        (command, name): (&str, &str),
        requested: &File,
        params: &RenameParams,
        file: &File,
        (index, resolver): (&WorkspaceIndex, &PackageResolver),
        stop: &Stop,
    ) -> bool {
        let prefer = self.default_package_prefer().await;
        let navigation = Navigation::new(index, resolver, prefer);
        let origin = crate::symbol_point(
            &requested.uri,
            &requested.doc.text,
            &requested.analysis,
            params.text_document_position.position,
        );
        let Some(scope) = navigation.symbol(command, origin) else {
            return false;
        };
        rename_check::word_places(&file.doc.text, name)
            .take_while(|_| stop.why().is_none())
            .filter_map(|at| u32::try_from(at).ok())
            .all(|at| {
                let point = RunPoint {
                    uri: file.uri.as_str(),
                    at,
                    enclosing_body: file.analysis.innermost_definition_body_span(at),
                };
                scope.is_of_another_release(&navigation, point)
            })
    }

    async fn checked_file(
        &self,
        uri: &Uri,
        doc: DocumentState,
        class_names: &WorkspaceClassNames,
        index: &WorkspaceIndex,
    ) -> File {
        let dialect = tcl_lsp_core::profile_for_dialect(&doc.dialect);
        let program = self.program_objects(uri, Some(index)).await;
        let analysis = self
            .analyse_with_workspace_classes(uri, &doc.text, dialect, class_names, program)
            .await;
        File {
            uri: uri.clone(),
            doc,
            analysis,
        }
    }
}

/// The files that run in one program with `edited`: the ones that load them,
/// all that those load, and the packages that `edited` require. A file that is
/// only beside them, or only loads the same helper, is a script of its own.
fn program_of(index: &WorkspaceIndex, edited: &[&str]) -> HashSet<String> {
    let mut placed = HashSet::new();
    let mut sources: Vec<(String, String)> = Vec::new();
    for (source, child) in index.resolved_sources() {
        placed.insert((source.uri.as_str(), source.range));
        sources.push((source.uri.clone(), child));
    }
    sources.extend(loads_by_name(index, &placed));
    let mut providers: HashMap<&str, Vec<&str>> = HashMap::new();
    for provide in index.package_provides() {
        providers
            .entry(&provide.name)
            .or_default()
            .push(&provide.uri);
    }
    let required: Vec<(String, String)> = index
        .package_requires()
        .flat_map(|require| {
            providers
                .get(require.name.as_str())
                .into_iter()
                .flatten()
                .map(|provider| (require.uri.clone(), (*provider).to_owned()))
        })
        .collect();
    let edited: HashSet<String> = edited.iter().map(|uri| (*uri).to_owned()).collect();
    let mut loads = Edges::default();
    let mut loaded_by = Edges::default();
    for (parent, child) in &sources {
        loads.add(parent, child);
        loaded_by.add(child, parent);
    }
    let mut users = loaded_by.reached_from(edited);
    let of_sources = loads.reached_from(users.clone());
    for (parent, child) in &required {
        loads.add(parent, child);
        loaded_by.add(child, parent);
        if of_sources.contains(child) {
            users.insert(parent.clone());
        }
    }
    let mut found = loaded_by.reached_from(users);
    found.extend(loads.reached_from(of_sources));
    found
}

/// The loads whose path is computed but ends in a written file name, with every
/// file of that name: at worst, a file too many is checked.
fn loads_by_name(index: &WorkspaceIndex, placed: &HashSet<(&str, Span)>) -> Vec<(String, String)> {
    let named: Vec<(&str, &str)> = index
        .sources()
        .filter(|source| !source.is_literal)
        .filter(|source| !placed.contains(&(source.uri.as_str(), source.range)))
        .filter_map(|source| Some((source.uri.as_str(), written_file_name(&source.raw_path)?)))
        .collect();
    if named.is_empty() {
        return Vec::new();
    }
    let mut files: HashMap<String, Vec<String>> = HashMap::new();
    for uri in index.document_uris() {
        let path = Uri::from_str(&uri).ok();
        let path = path.as_ref().and_then(Uri::to_file_path);
        if let Some(name) = path.as_ref().and_then(|path| path.file_name()) {
            let name = name.to_string_lossy().into_owned();
            files.entry(name).or_default().push(uri);
        }
    }
    named
        .into_iter()
        .flat_map(|(parent, name)| {
            let children = files.get(name).into_iter().flatten();
            children.map(|child| (parent.to_owned(), child.clone()))
        })
        .collect()
}

/// `h.tcl` in `[file dirname [info script]]/h.tcl` and in `[file join $d h.tcl]`.
fn written_file_name(raw_path: &str) -> Option<&str> {
    let name = raw_path
        .trim_end_matches([']', '"', '}'])
        .rsplit(['/', ' ', '\t'])
        .next()?
        .trim_start_matches(['"', '{']);
    (!name.is_empty() && !name.contains(['$', '[', ']', '\\'])).then_some(name)
}

#[derive(Default)]
struct Edges<'a>(HashMap<&'a str, Vec<&'a str>>);

impl<'a> Edges<'a> {
    fn add(&mut self, from: &'a str, to: &'a str) {
        self.0.entry(from).or_default().push(to);
    }

    fn reached_from(&self, start: HashSet<String>) -> HashSet<String> {
        let mut open: Vec<String> = start.iter().cloned().collect();
        let mut found = start;
        while let Some(next) = open.pop() {
            for target in self.0.get(next.as_str()).into_iter().flatten() {
                if found.insert((*target).to_owned()) {
                    open.push((*target).to_owned());
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(files: &[(&str, &str)]) -> WorkspaceIndex {
        let mut index = crate::new_workspace_index();
        for (uri, source) in files {
            let analysis = tcl_compiler::analyser::Analyser::new()
                .analyse(source, "tcl9.0")
                .clone();
            index.replace_document(uri, &analysis);
        }
        index
    }

    #[test]
    fn a_list_of_methods_is_found_in_any_place() {
        let registry =
            tcl_lsp_core::registry_for_dialect_profile(tcl_lsp_core::profile_for_dialect("tcl9.0"));
        for (text, lists) in [
            ("puts [info class methods C]", true),
            ("if {[info object methods $o -all] eq {}} {}", true),
            ("set a 1;info class methods C", true),
            ("proc p {} {info class \\\n  methods C}", true),
            ("\"info\" class methods C", true),
            ("info class superclasses C", false),
            ("# the info about methods", false),
        ] {
            assert_eq!(lists_methods(text, registry), lists, "{text}");
        }
    }

    #[test]
    fn a_program_is_what_loads_a_file_and_what_it_loads() {
        let index = index(&[
            (
                "file:///a/shape.tcl",
                "package provide shape 1\npackage require log",
            ),
            ("file:///a/beside.tcl", "proc beside {} {}"),
            (
                "file:///b/draw.tcl",
                "package provide draw 1\npackage require shape",
            ),
            ("file:///c/app.tcl", "package require draw"),
            ("file:///d/log.tcl", "package provide log 1"),
            ("file:///e/other.tcl", "package require log"),
        ]);
        let mut found: Vec<String> = program_of(&index, &["file:///a/shape.tcl"])
            .into_iter()
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                "file:///a/shape.tcl",
                "file:///b/draw.tcl",
                "file:///c/app.tcl",
                "file:///d/log.tcl",
            ]
        );
    }

    #[test]
    fn a_shared_helper_does_not_join_the_scripts_that_load_it() {
        let index = index(&[
            ("file:///a/one.tcl", "source help.tcl"),
            ("file:///a/two.tcl", "source help.tcl"),
            ("file:///a/help.tcl", "source deep.tcl"),
            ("file:///a/deep.tcl", "proc deep {} {}"),
            ("file:///a/all.tcl", "source three.tcl\nsource four.tcl"),
            ("file:///a/three.tcl", "source help.tcl"),
            ("file:///a/four.tcl", "source help.tcl"),
        ]);
        let program = |edited: &str| {
            let mut found: Vec<String> = program_of(&index, &[&format!("file:///a/{edited}.tcl")])
                .iter()
                .map(|uri| uri["file:///a/".len()..].replace(".tcl", ""))
                .collect();
            found.sort();
            found.join(" ")
        };
        assert_eq!(program("one"), "deep help one");
        assert_eq!(program("three"), "all deep four help three");
        assert_eq!(program("deep"), "all deep four help one three two");
    }

    #[test]
    fn a_computed_path_links_the_file_it_names() {
        for (path, is_linked) in [
            ("[file dirname [info script]]/helper.tcl", true),
            ("\"[file dirname [info script]]/helper.tcl\"", true),
            ("[file dirname [file normalize $argv0]]/helper.tcl", true),
            ("[file join $elsewhere helper.tcl]", true),
            ("[file dirname [info script]]/$name.tcl", false),
            ("[file dirname [info script]]/other.tcl", false),
            ("missing/helper.tcl", false),
        ] {
            let main = format!("source {path}\n");
            let index = index(&[
                ("file:///a/main.tcl", main.as_str()),
                ("file:///a/helper.tcl", "proc help {} {}\n"),
            ]);
            let program = program_of(&index, &["file:///a/main.tcl"]);
            assert_eq!(
                program.contains("file:///a/helper.tcl"),
                is_linked,
                "{path}"
            );
        }
    }
}
