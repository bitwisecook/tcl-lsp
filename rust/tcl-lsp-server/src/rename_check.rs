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
use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
use std::path::Path;
use std::str::FromStr as _;
use std::sync::{Arc, PoisonError};

use tcl_compiler::alias::is_unresolved_handler;
use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::naming::key_tail;
use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
use tcl_lexer::{LexerConfig, Span};
use tcl_lsp_core::definition::LspRange;
use tcl_lsp_core::package_resolver::PackageResolver;
use tcl_lsp_core::rename_check::{
    self, Renamed, RenamedDocument, has_a_built_name, has_a_pattern_for_one, has_word,
};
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
use crate::written_loads::{WrittenLoads, WrittenNames, can_load_both};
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

/// Whether `text` seems to call an object with a member whose name it computes
/// or writes with an escape: `$pet $m`, `[make] $m`, `$pet spe\\x61k`.
fn calls_a_computed_member(text: &str) -> bool {
    let is_computed = |word: &str| {
        word.starts_with(['$', '[']) || word.find('\\').is_some_and(|at| at + 1 < word.len())
    };
    text.lines().any(|line| {
        let (mut receiver, mut ends_a_command) = (None, true);
        line.split_whitespace().any(|word| {
            let is_first = std::mem::replace(&mut ends_a_command, word.ends_with([';', '{']));
            let was_receiver = receiver.replace(
                word.ends_with(']')
                    || match word.rfind(['{', '[', ';', '"']) {
                        Some(at) => word[at + 1..].starts_with('$'),
                        None => is_first && word.starts_with('$'),
                    },
            );
            was_receiver == Some(true) && is_computed(word)
        })
    })
}

/// What the rename changes the definition of in the self-contained ones of the
/// `linked` files.
fn made_in(
    files: &[File],
    linked: &HashSet<String>,
    changes: &HashMap<Uri, Vec<TextEdit>>,
) -> HashSet<String> {
    (files.iter())
        .filter(|file| linked.contains(file.uri.as_str()))
        .map(|file| (file, file.edited_definitions(changes)))
        .filter(|(file, made)| file.is_self_contained(made))
        .flat_map(|(_, made)| made)
        .collect()
}

/// The procedures whose bodies hold all edits of the rename. `None` if an edit
/// stands somewhere else.
fn procedures_around(
    files: &[File],
    changes: &HashMap<Uri, Vec<TextEdit>>,
) -> Option<HashSet<String>> {
    let edits = changes.iter().flat_map(|(uri, edits)| {
        let file = files.iter().find(|file| file.uri == *uri);
        edits.iter().map(move |edit| {
            let file = file?;
            let at = crate::offset_at(&file.doc.text, edit.range.start);
            let mut procedures = file.analysis.all_procs.iter();
            let (name, _) = procedures.find(|(_, procedure)| {
                procedure.body_span.start() <= at && at < procedure.body_span.end()
            })?;
            Some(name.clone())
        })
    });
    edits.collect()
}

/// The files that make the class that is renamed. A script can use a class that
/// it doesn't make: another file does.
fn makers_of<'a>(old: &Renamed, requested: &Uri, index: &'a WorkspaceIndex) -> HashSet<&'a str> {
    if old.command.is_some() {
        return HashSet::new();
    }
    (index
        .class_definitions(&old.name, requested.as_str())
        .into_iter())
    .map(|class| class.uri.as_str())
    .collect()
}

/// What `changes` rename in `files`, with the classes below the renamed one's.
fn renamed_in(
    files: &[File],
    changes: &HashMap<Uri, Vec<TextEdit>>,
    new_name: &str,
    index: &WorkspaceIndex,
) -> Option<Renamed> {
    let documents: Vec<_> = files.iter().map(|file| file.renamed(changes)).collect();
    let mut old = rename_check::renamed(&documents, new_name)?;
    old.named_by.extend(names_below(&old.makers, index));
    Some(old)
}

/// The last parts of the names of all classes below `classes`.
fn names_below(classes: &[String], index: &WorkspaceIndex) -> Vec<String> {
    let mut found: Vec<&str> = classes.iter().map(String::as_str).collect();
    let mut next = 0;
    while let Some(class) = found.get(next) {
        for below in index.subclasses_of(class) {
            if !found.contains(&below.qualified_name.as_str()) {
                found.push(&below.qualified_name);
            }
        }
        next += 1;
    }
    (found[classes.len()..].iter())
        .map(|class| key_tail(class).to_owned())
        .collect()
}

/// Whether `text` lists commands by a pattern that finds only one of the two
/// names: `info commands wor*`, or any pattern beside `info procs`. Without a
/// list, a pattern is compared with something else.
fn lists_names_for_one(text: &str, old_name: &str, new_name: &str) -> bool {
    let is_edge = |c: char| c.is_whitespace() || "{}\";]".contains(c);
    let mut lists_all = false;
    for (at, info) in text.match_indices("info ") {
        let rest = text[at + info.len()..].trim_start();
        let kind = rest.split(is_edge).next().unwrap_or_default();
        let lists = kind.len() > 2
            && ["commands", "procs"]
                .iter()
                .any(|all| all.starts_with(kind));
        if !lists && !matches!(kind, "class" | "object") {
            continue;
        }
        let rest = rest[kind.len()..].trim_start_matches([' ', '\t']);
        let names = rest.trim_start_matches(['{', '"']);
        let names = names.split(is_edge).next().unwrap_or_default();
        if lists && has_a_pattern_for_one(names, old_name, new_name) {
            return true;
        }
        lists_all |= !lists || names.is_empty() || names.contains(['*', '?']);
    }
    lists_all && has_a_pattern_for_one(text, old_name, new_name)
}

/// Whether `text` has pieces of the procedure's name that a call can put
/// together.
fn can_build(text: &str, old: &Renamed) -> bool {
    old.command.is_some() && has_a_built_name(text, &old.name)
}

/// Whether a file with `text` can use what is renamed or its new name.
fn may_see_the_rename(
    text: &str,
    old: &Renamed,
    new_name: &str,
    registry: &CommandRegistry,
) -> bool {
    // All but the members of a class go by their own qualified name.
    let is_member = old.named_by.iter().any(|name| !name.contains("::"));
    has_word(text, &old.name)
        || has_word(text, new_name)
        || can_build(text, old)
        || has_a_pattern_for_one(text, &old.name, new_name)
        || old.changes_export && lists_methods(text, registry)
        || old.command.is_none() && runs_unresolved(text, registry)
        || old.named_by.iter().any(|class| has_word(text, class))
        || is_member && calls_a_computed_member(text)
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

    /// The procedures and classes of the file with an edit at their name, or in
    /// the definition of the class but not in the body of a method.
    fn edited_definitions(&self, changes: &HashMap<Uri, Vec<TextEdit>>) -> HashSet<String> {
        let edits: Vec<u32> = (changes.get(&self.uri).into_iter().flatten())
            .map(|edit| crate::offset_at(&self.doc.text, edit.range.start))
            .collect();
        let is_edited =
            |name: Span| (edits.iter()).any(|at| name.start() <= *at && *at < name.end());
        let procedures = (self.analysis.all_procs.iter())
            .filter(|(_, procedure)| is_edited(procedure.name_span))
            .map(|(name, _)| name.clone());
        let classes = (self.analysis.all_classes.iter())
            .filter(|(_, class)| class.creation_offset.is_some())
            .filter(|(_, class)| {
                let methods = class.methods.values().chain(class.class_methods.values());
                let bodies: Vec<Span> = methods
                    .chain(&class.constructors)
                    .chain(&class.destructor)
                    .map(|method| method.body_span)
                    .collect();
                let is_in = |at: u32, span: &Span| span.start() <= at && at < span.end();
                is_edited(class.name_span)
                    || (edits.iter()).any(|&at| {
                        is_in(at, &class.body_span) && !bodies.iter().any(|body| is_in(at, body))
                    })
            })
            .map(|(name, _)| name.clone());
        procedures.chain(classes).collect()
    }

    /// Whether the file always uses a definition of its own of one of `names`,
    /// with the classes among them that it inherits from.
    fn is_self_contained(&self, names: &HashSet<String>) -> bool {
        let is_here = |name: &str, at: Span| {
            let word = (self.doc.text).get(at.start() as usize..at.end() as usize);
            word.is_some_and(|word| has_word(word, key_tail(name))) && self.always_runs(at.start())
        };
        let (procedures, classes) = (&self.analysis.all_procs, &self.analysis.all_classes);
        let makes_class = |name: &str| {
            (classes.get(name)).is_some_and(|class| {
                class.creation_offset.is_some() && is_here(name, class.name_span)
            })
        };
        let inherits_here = |name: &str| {
            let class = classes.get(name);
            let mut above = (class.into_iter())
                .flat_map(|class| class.superclasses.iter().chain(&class.mixins));
            above.all(|above| {
                let mut same = names.iter().filter(|it| key_tail(it) == key_tail(above));
                same.all(|it| makes_class(it))
            })
        };
        names.iter().any(|name| {
            let procedure = procedures.get(name);
            procedure.is_some_and(|it| is_here(name, it.name_span))
                || makes_class(name) && inherits_here(name)
        })
    }

    /// The text without the bodies of `procedures`, if loading the file always
    /// makes each of them. Whichever copy is loaded last replaces all of them.
    fn text_beside_copies(&self, procedures: &HashSet<String>) -> Option<String> {
        let mut text = self.doc.text.to_string();
        for name in procedures {
            let procedure = self.analysis.all_procs.get(name)?;
            let (name, body) = (procedure.name_span, procedure.body_span);
            let is_here = (self
                .doc
                .text
                .get(name.start() as usize..name.end() as usize))
            .is_some_and(|word| has_word(word, key_tail(&procedure.qualified_name)));
            if !is_here || !self.always_runs(name.start()) {
                return None;
            }
            let (from, to) = (body.start() as usize, body.end() as usize);
            text.get(from..to)?;
            text.replace_range(from..to, &" ".repeat(to - from));
        }
        Some(text)
    }

    /// Whether the file makes the code with the edits again and has nothing else
    /// that concerns the rename.
    fn is_a_copy(&self, edited: &HashSet<String>, sees_it: impl Fn(&str) -> bool) -> bool {
        !edited.is_empty() && (self.text_beside_copies(edited)).is_some_and(|text| !sees_it(&text))
    }

    /// Whether every edited definition of the file is one of `names`, or a class
    /// that inherits from its own copy of one.
    fn edits_only_kin_of(
        &self,
        names: &HashSet<String>,
        changes: &HashMap<Uri, Vec<TextEdit>>,
    ) -> bool {
        let mut kin: Vec<&str> = (self.analysis.all_classes.iter())
            .filter(|(name, class)| names.contains(*name) && class.creation_offset.is_some())
            .map(|(name, _)| name.as_str())
            .collect();
        loop {
            let below = self.analysis.all_classes.iter().find(|(name, class)| {
                let mut above = class.superclasses.iter().chain(&class.mixins);
                !kin.contains(&name.as_str())
                    && above.any(|above| kin.iter().any(|it| key_tail(it) == key_tail(above)))
            });
            let Some((name, _)) = below else {
                break;
            };
            kin.push(name);
        }
        let edited = self.edited_definitions(changes);
        (edited.iter()).all(|name| names.contains(name) || kin.contains(&name.as_str()))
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
            // The span of a braced word may end before its last brace.
            let braced = text
                .get(body.start() as usize..)
                .and_then(|rest| rest.strip_prefix('{')?.get(..words[word].len()))
                .filter(|inner| *inner == words[word]);
            let (true, Some(inner)) = (is_namespace, braced) else {
                return false;
            };
            (script, base) = (inner, body.start() + 1);
        }
    }
}

/// The last part of the name at `at`.
fn word_at(text: &str, at: u32) -> &str {
    let is_end = |c: char| c.is_whitespace() || "{}[]()\";$:".contains(c);
    let at = text.floor_char_boundary(at as usize);
    let start = text[..at].rfind(is_end).map_or(0, |end| {
        end + text[end..].chars().next().map_or(0, char::len_utf8)
    });
    let end = text[at..].find(is_end).map_or(text.len(), |end| at + end);
    &text[start..end]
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
        let at = params.text_document_position.position;
        let old = (asked.as_deref()).map_or("", |text| word_at(text, crate::offset_at(text, at)));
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
                    self.settle_call_sites(uri, old).await;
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
        let mut edit = self.rename_edits_in(params, index, stop).await?;
        if edit.is_none()
            && let Some(refusal) = self.method_is_removed(params, index).await
        {
            return Err(rename_refusal_error(refusal, uri));
        }
        if let Some(changes) = edit.as_mut().and_then(|edit| edit.changes.as_mut())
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

    /// The files that `changes` edits, the one of the request first.
    async fn edited_files(
        &self,
        requested: &Uri,
        changes: &HashMap<Uri, Vec<TextEdit>>,
        class_names: &WorkspaceClassNames,
        index: &WorkspaceIndex,
    ) -> Vec<File> {
        let mut files = Vec::new();
        let mut others: Vec<&Uri> = changes.keys().filter(|uri| *uri != requested).collect();
        others.sort_unstable_by_key(|uri| uri.as_str());
        for uri in std::iter::once(requested).chain(others) {
            if let Some(doc) = self.read_document(uri).await {
                files.push(self.checked_file(uri, doc, class_names, index).await);
            }
        }
        files
    }

    /// Why the edits would change what the program does. Takes out of `changes`
    /// the scripts that only have a definition of the same name.
    async fn rename_leaves_a_fault(
        &self,
        params: &RenameParams,
        changes: &mut HashMap<Uri, Vec<TextEdit>>,
        index: &WorkspaceIndex,
        stop: &Stop,
    ) -> Option<RenameRefusal> {
        let class_names = WorkspaceClassNames::of(index);
        let requested = &params.text_document_position.text_document.uri;
        let mut files = self
            .edited_files(requested, changes, &class_names, index)
            .await;
        let old = renamed_in(&files, changes, &params.new_name, index)?;
        let programs = self.programs(index).await;
        let linked = programs.of(&[requested.as_str()]);
        let joined = programs.all_that_run_with(HashSet::from([requested.as_str().to_owned()]));
        let made_here = made_in(&files, &linked, changes);
        // An unrelated script with a definition of its own.
        let is_separate = |file: &File| {
            !joined.contains(file.uri.as_str())
                && !programs.may_join(requested.as_str(), file.uri.as_str())
                && file.is_self_contained(&made_here)
        };
        let separate: HashSet<String> = (files.iter())
            .filter(|file| is_separate(file) && file.edits_only_kin_of(&made_here, changes))
            .map(|file| file.uri.as_str().to_owned())
            .collect();
        programs.leave_out(&separate, requested, changes);
        files.retain(|file| file.uri == *requested || changes.contains_key(&file.uri));
        let program = programs.of(&Vec::from_iter(files.iter().map(|file| file.uri.as_str())));
        let uses_it = |uri: &Uri, doc: &DocumentState| {
            program.contains(uri.as_str())
                || old.named_by.iter().any(|class| has_word(&doc.text, class))
                // A script whose loads can't be read may load both files.
                || programs.may_join(requested.as_str(), uri.as_str())
                    && (has_word(&doc.text, &old.name)
                        || lists_names_for_one(&doc.text, &old.name, &params.new_name))
        };
        let makers = makers_of(&old, requested, index);
        let copied = procedures_around(&files, changes).unwrap_or_default();
        let registry = self
            .registry_for_document(&files[0].uri, &files[0].doc.dialect)
            .await;
        // A copy, because a writer that waits for the lock keeps readers out.
        let resolver = self.package_resolver.read().await.clone();
        let edited: HashSet<&Uri> = files.iter().map(|file| &file.uri).collect();
        let mut candidates = Vec::new();
        for uri in (index.document_uris().iter()).filter_map(|uri| Uri::from_str(uri).ok()) {
            if stop.why().is_some() {
                return None;
            }
            let is_near = program.contains(uri.as_str()) || makers.contains(uri.as_str());
            let is_beside = programs.may_join(requested.as_str(), uri.as_str());
            if !is_near && !is_beside && old.named_by.is_empty() || edited.contains(&uri) {
                continue;
            }
            if let Some(doc) = self.read_document(&uri).await
                && (is_near || uses_it(&uri, &doc))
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
            let is_in_it = uses_it(uri, &file.doc) || !file.definitions(&old).is_empty();
            let sees_it = |text: &str| may_see_the_rename(text, &old, &params.new_name, &registry);
            let has_its_own = !joined.contains(uri.as_str()) && file.is_self_contained(&made_here)
                || file.is_a_copy(&copied, sees_it);
            if !is_in_it || has_its_own {
                continue;
            }
            let replaces_it = !file.definitions(&old).is_empty()
                && joined.contains(uri.as_str())
                && programs.have_different_packages(requested.as_str(), uri.as_str());
            let is_other = match &old.command {
                Some(command) if !replaces_it => {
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
                _ => false,
            };
            if !is_other {
                files.push(file);
            }
        }
        let documents: Vec<_> = files.iter().map(|file| file.renamed(changes)).collect();
        rename_check::refusal_while(&documents, &params.new_name, &|| stop.why().is_none())
    }

    /// The files that can run together with one that has the word `old`, each
    /// with its configuration.
    pub(crate) async fn files_near(
        &self,
        uri: &Uri,
        old: &str,
    ) -> HashMap<Uri, tcl_lsp_db::AnalyserConfig> {
        let index = self.workspace_index.read().await.clone();
        let programs = self.programs(&index).await;
        let files: Vec<(Uri, tcl_lsp_db::SourceFile)> = {
            let files = self.db_files.lock().await;
            files
                .iter()
                .map(|(uri, &file)| (uri.clone(), file))
                .collect()
        };
        let with_the_word = {
            let db = self.db.snapshot("files_near").await;
            (files.iter())
                .filter(|(_, file)| !old.is_empty() && file.text(&*db).contains(old))
                .map(|(uri, _)| uri.as_str().to_owned())
                .chain([uri.as_str().to_owned()])
                .collect()
        };
        let near = programs.all_that_run_with(with_the_word);
        let mut found = HashMap::new();
        for (uri, _) in files {
            if near.contains(uri.as_str()) {
                let config = self.resolved_db_config(&uri).await;
                found.insert(uri, config);
            }
        }
        found
    }

    /// Which files of `index` run together.
    async fn programs(&self, index: &WorkspaceIndex) -> Programs {
        let hash = |text: &str| BuildHasherDefault::<DefaultHasher>::default().hash_one(text);
        let uris: HashSet<String> = index.document_uris().into_iter().collect();
        let open: HashMap<String, Arc<str>> = {
            let docs = self.documents.lock("rename_programs").await;
            (docs.iter())
                .filter(|(uri, _)| uris.contains(uri.as_str()))
                .map(|(uri, doc)| (uri.as_str().to_owned(), Arc::clone(&doc.text)))
                .collect()
        };
        let closed: Vec<(String, tcl_lsp_db::SourceFile)> = {
            let files = self.db_files.lock().await;
            (files.iter())
                .map(|(uri, &file)| (uri.as_str().to_owned(), file))
                .filter(|(uri, _)| uris.contains(uri) && !open.contains_key(uri))
                .collect()
        };
        let mut names = HashMap::new();
        let mut changed: Vec<(String, u64, Arc<str>)> = Vec::new();
        {
            // The texts are copied, because a snapshot holds up every edit.
            let db = self.db.snapshot("rename_programs").await;
            let kept =
                (self.documents.written_names.lock()).unwrap_or_else(PoisonError::into_inner);
            let mut look = |uri: String, text: &str| {
                let now = hash(text);
                match kept.get(&uri) {
                    Some((of, known)) if *of == now => {
                        names.insert(uri, (now, Arc::clone(known)));
                    }
                    _ => changed.push((uri, now, text.into())),
                }
            };
            for (uri, text) in &open {
                look(uri.clone(), text);
            }
            for (uri, file) in closed {
                look(uri, file.text(&*db));
            }
        }
        for (uri, now, text) in changed {
            names.insert(uri, (now, Arc::new(WrittenNames::of(&text))));
        }
        let written = WrittenLoads::of(&names);
        *(self.documents.written_names.lock()).unwrap_or_else(PoisonError::into_inner) = names;
        Programs::of_index(index, written)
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
        let mut places = rename_check::word_places(&file.doc.text, name)
            .take_while(|_| stop.why().is_none())
            .filter_map(|at| u32::try_from(at).ok())
            .peekable();
        // A pattern can match the name without a place that writes it.
        places.peek().is_some()
            && places.all(|at| {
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

#[cfg(test)]
fn program_of(index: &WorkspaceIndex, edited: &[&str]) -> HashSet<String> {
    Programs::of_index(index, WrittenLoads::default()).of(edited)
}

/// Which files of the workspace load each other.
struct Programs {
    /// A file with one that it loads by its name.
    sources: Vec<(String, String)>,
    /// A file with one that provides a package it requires.
    required: Vec<(String, String)>,
    /// A test file with one whose name it gives to a procedure of its helper,
    /// such as `useLocal queue.tcl struct::queue`.
    tested: Vec<(String, String)>,
    /// The files that provide a package, with its name.
    provided: HashSet<(String, String)>,
    /// The files of packages, with the `pkgIndex.tcl` that registers them.
    registered: HashSet<(String, String)>,
    /// The files with a `source` whose path says nothing about the file.
    unread: Vec<String>,
}

impl Programs {
    /// Takes the scripts in `separate` and the files that only they use out of
    /// `changes`.
    fn leave_out(
        &self,
        separate: &HashSet<String>,
        requested: &Uri,
        changes: &mut HashMap<Uri, Vec<TextEdit>>,
    ) {
        if separate.is_empty() {
            return;
        }
        let joined = self.all_that_run_with(HashSet::from([requested.as_str().to_owned()]));
        changes.retain(|uri, _| {
            uri == requested
                || !separate.contains(uri.as_str())
                    && (joined.contains(uri.as_str())
                        || self.of(&[uri.as_str()]).is_disjoint(separate))
        });
    }

    fn of_index(index: &WorkspaceIndex, written: WrittenLoads) -> Self {
        let mut placed = HashSet::new();
        let mut sources: Vec<(String, String)> = Vec::new();
        for (source, child) in index.resolved_sources() {
            placed.insert((source.uri.as_str(), source.range));
            sources.push((source.uri.clone(), child));
        }
        sources.extend(loads_by_name(index, &placed));
        let computes: HashSet<&str> = (index.sources())
            .filter(|source| !source.is_literal && written_file_name(&source.raw_path).is_none())
            .map(|source| source.uri.as_str())
            .collect();
        // Each load counts, whatever else the script names or loads.
        let unread = (index.sources())
            .filter(|source| !source.is_literal)
            .filter(|source| !placed.contains(&(source.uri.as_str(), source.range)))
            .filter(|source| !written.has_all_names_of(&source.uri, &source.raw_path))
            .map(|source| source.uri.clone())
            .collect();
        let (tested, loads): (Vec<_>, Vec<_>) =
            (written.loads.into_iter()).partition(|(parent, _)| {
                Path::new(parent)
                    .extension()
                    .is_some_and(|end| end == "test")
                    && !computes.contains(parent.as_str())
            });
        sources.extend(loads);
        let mut providers: HashMap<&str, Vec<&str>> = HashMap::new();
        for provide in index.package_provides() {
            // The index doesn't tell a question from a package that is provided.
            if (written.questions).contains(&(provide.uri.clone(), provide.at)) {
                continue;
            }
            providers
                .entry(&provide.name)
                .or_default()
                .push(&provide.uri);
        }
        for (package, _, files) in &written.packages {
            let known = providers.entry(package).or_default();
            known.extend(files.iter().map(String::as_str));
        }
        let required: Vec<(String, String)> = index
            .package_requires()
            .flat_map(|require| {
                let files = providers.get(require.name.as_str()).into_iter().flatten();
                files.map(|provider| (require.uri.clone(), (*provider).to_owned()))
            })
            .collect();
        // One script loads all files of a package.
        for (_, _, files) in &written.packages {
            let (Some(first), Some(last)) = (files.first(), files.last()) else {
                continue;
            };
            let pairs = files.iter().zip(files.iter().skip(1));
            sources.extend(pairs.map(|(one, next)| (one.clone(), next.clone())));
            if files.len() > 1 {
                sources.push((last.clone(), first.clone()));
            }
        }
        let provided = (providers.iter())
            .flat_map(|(package, files)| {
                files
                    .iter()
                    .map(|file| ((*file).to_owned(), (*package).to_owned()))
            })
            .collect();
        let registered = (written.packages.into_iter())
            .flat_map(|(_, by, files)| files.into_iter().map(move |file| (file, by.clone())))
            .collect();
        Self {
            sources,
            required,
            tested,
            provided,
            registered,
            unread,
        }
    }

    /// The files that run in one program with `edited`: the ones that load
    /// them, all that those load, the packages that `edited` require, those
    /// that a user of `edited` takes from the same `pkgIndex.tcl`, and the
    /// tests of `edited`. A file that is only beside them, or only loads the same helper, is a
    /// script of its own.
    fn of(&self, edited: &[&str]) -> HashSet<String> {
        let edited: HashSet<String> = edited.iter().map(|uri| (*uri).to_owned()).collect();
        let mut loads = Edges::default();
        let mut loaded_by = Edges::default();
        for (parent, child) in &self.sources {
            loads.add(parent, child);
            loaded_by.add(child, parent);
        }
        let tested = (self.tested.iter())
            .filter(|(test, _)| edited.contains(test))
            .map(|(_, child)| child.clone());
        let edited: HashSet<String> = tested.chain(edited.iter().cloned()).collect();
        let mut users = loaded_by.reached_from(edited);
        let of_sources = loads.reached_from(users.clone());
        let tests: Vec<String> = (self.tested.iter())
            .filter(|(_, child)| users.contains(child))
            .map(|(test, _)| test.clone())
            .collect();
        for (parent, child) in &self.required {
            loads.add(parent, child);
            loaded_by.add(child, parent);
            if of_sources.contains(child) {
                users.insert(parent.clone());
            }
        }
        let mut found = loaded_by.reached_from(users);
        found.extend(loads.reached_from(of_sources.clone()));
        found.extend(self.packages_beside(&of_sources));
        found.extend(tests);
        found
    }

    fn packages_beside(&self, files: &HashSet<String>) -> HashSet<String> {
        let mut registrars: HashMap<&str, Vec<&str>> = HashMap::new();
        for (file, by) in &self.registered {
            registrars.entry(file).or_default().push(by);
        }
        let of = |file: &str| registrars.get(file).into_iter().flatten().copied();
        let taken: HashSet<(&str, &str)> = (self.required.iter())
            .filter(|(_, file)| files.contains(file))
            .flat_map(|(user, file)| of(file).map(move |by| (user.as_str(), by)))
            .collect();
        (self.required.iter())
            .filter(|(user, file)| of(file).any(|by| taken.contains(&(user.as_str(), by))))
            .map(|(_, file)| file.clone())
            .collect()
    }

    /// Whether the files are not two releases of one package.
    fn have_different_packages(&self, one: &str, other: &str) -> bool {
        let of = |uri: &str| -> HashSet<&str> {
            (self.provided.iter())
                .filter(|(file, _)| file == uri)
                .map(|(_, package)| package.as_str())
                .collect()
        };
        let (one, other) = (of(one), of(other));
        !one.is_empty() && !other.is_empty() && one.is_disjoint(&other)
    }

    /// All files that one script can load together with one of `files`.
    fn all_that_run_with(&self, files: HashSet<String>) -> HashSet<String> {
        let mut loads = Edges::default();
        let mut loaded_by = Edges::default();
        let all = (self.sources.iter())
            .chain(&self.required)
            .chain(&self.tested);
        for (parent, child) in all {
            loads.add(parent, child);
            loaded_by.add(child, parent);
        }
        loads.reached_from(loaded_by.reached_from(files))
    }

    /// Whether a script near both files can load them, for all that one can
    /// read of it.
    fn may_join(&self, one: &str, other: &str) -> bool {
        (self.unread.iter()).any(|loader| can_load_both(loader, one, other))
    }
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
    fn a_file_that_asks_for_a_package_does_not_provide_it() {
        let files = [
            (
                "file:///a/one.tcl",
                "package require Tcl 8.5\nproc one {} {}\n",
            ),
            (
                "file:///a/two.tcl",
                "puts [package provide Tcl]\nputs [expr {[package vsatisfies [package provide Tcl] 9]}]\n",
            ),
            (
                "file:///a/lib.tcl",
                "# package provide lib\nputs {package provide lib}\n\
                 if {[package provide lib] ne {}} return\npackage provide lib 1\n",
            ),
            ("file:///a/user.tcl", "package require lib\n"),
        ];
        let names =
            files.map(|(uri, text)| (uri.to_owned(), (0, Arc::new(WrittenNames::of(text)))));
        let programs = Programs::of_index(&index(&files), WrittenLoads::of(&names.into()));
        let of = |uri: &str| programs.of(&[uri]).len();
        assert_eq!(of("file:///a/two.tcl"), 1);
        assert_eq!(of("file:///a/one.tcl"), 1);
        assert_eq!(of("file:///a/lib.tcl"), 2);
    }

    #[test]
    fn a_computed_member_concerns_only_the_members_of_a_class() {
        let registry =
            tcl_lsp_core::registry_for_dialect_profile(tcl_lsp_core::profile_for_dialect("tcl9.0"));
        let sees = |named_by: &str, command: Option<&str>| {
            let old = Renamed {
                name: "speak".to_owned(),
                makers: Vec::new(),
                named_by: vec![named_by.to_owned()],
                changes_export: false,
                command: command.map(str::to_owned),
                is_class: false,
            };
            may_see_the_rename("$pet $member\n", &old, "talk", registry)
        };
        assert!(sees("Pet", None));
        assert!(!sees("zoo::speak", Some("::zoo::speak")));
        assert!(!sees("zoo::speak", None));
    }

    #[test]
    fn a_call_with_a_computed_member_is_found() {
        for (text, calls) in [
            ("$pet $m", true),
            ("puts [$pet $m]", true),
            ("puts [[make] $m]", true),
            ("foreach o [list [make]] {$o $m}", true),
            ("$pet spe\\x61k", true),
            ("$pet [name of]", true),
            ("$pet speak $loudly", false),
            ("set pet $m", false),
            ("puts $pet $m", false),
            ("if {$a} { $pet $m }", true),
            ("$pet \\\n speak", false),
        ] {
            assert_eq!(calls_a_computed_member(text), calls, "{text}");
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
