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

//! Words that name a method of a class which another file may create, read by
//! name: `$obj m` and `[CLS new] m`, and the words of `oo::define CLS …` that
//! name `m` without declaring it (`export m`, `filter m`, `forward f my m`).

use std::collections::{HashMap, HashSet};

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_diagnostics::analyser::indirection::in_effect;
use tcl_lexer::{Span, Token, TokenType};
use tcl_model::class_members::MemberSide;
use tcl_registry::MethodDispatchKind;
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_syntax::{glob, naming};

use super::{NamedScan, literal_through, sole_token, whole_variable};
use crate::call_resolution::{command_indirection, namespace_context_at};

/// The commands the workspace's files create, by rooted name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceCommands {
    pub classes: HashSet<String>,
    pub procedures: HashSet<String>,
    /// The classes their namespaces export.
    pub exported: HashSet<String>,
    pub replaced: ReplacedManufacturers,
    /// Every method name a class of the workspace declares.
    pub methods: HashSet<String>,
    /// The procedures and classes whose calls cannot return an instance the
    /// request is about.
    pub unrelated: HashSet<String>,
}

/// The classes on which a manufacturer word may run another method.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplacedManufacturers {
    every_word: HashSet<String>,
    words: HashMap<String, HashSet<String>>,
    hidden: HashMap<String, HashSet<String>>,
}

impl ReplacedManufacturers {
    pub fn replace_all(&mut self, class: &str) {
        self.every_word.insert(class.to_owned());
    }

    pub fn replace(&mut self, class: &str, word: &str) {
        self.words
            .entry(class.to_owned())
            .or_default()
            .insert(word.to_owned());
    }

    /// The class object no longer exports `word`.
    pub fn hide(&mut self, class: &str, word: &str) {
        self.hidden
            .entry(class.to_owned())
            .or_default()
            .insert(word.to_owned());
    }

    /// The classes with a method of their own for some manufacturer word.
    pub fn classes(&self) -> impl Iterator<Item = &String> {
        self.every_word.iter().chain(self.words.keys())
    }

    #[must_use]
    pub fn contains(&self, class: &str, word: &str) -> bool {
        self.runs_method(class, word) || holds(&self.hidden, class, word)
    }

    fn runs_method(&self, class: &str, word: &str) -> bool {
        self.every_word.contains(class) || holds(&self.words, class, word)
    }

    /// Whether `class word` is an error.
    fn fails(&self, class: &str, word: &str) -> bool {
        !self.runs_method(class, word) && holds(&self.hidden, class, word)
    }
}

fn holds(table: &HashMap<String, HashSet<String>>, class: &str, word: &str) -> bool {
    table.get(class).is_some_and(|words| words.contains(word))
}

/// The words of one document that spell a method's name after a receiver or in
/// a class definition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceMethodWords {
    /// The words that name the method on a known class.
    pub named: Vec<WorkspaceMethodWord>,
    /// Selectors after `[CLS new]` where `CLS` is another command, or runs a
    /// method of its own for `new`.
    pub elsewhere: Vec<Span>,
    /// The selectors of `elsewhere`, and of calls that fail, which cannot
    /// reach an instance the request is about.
    pub unrelated: Vec<Span>,
}

/// What `[CLS word ...]` returns.
enum Constructed {
    Instance(String),
    /// The result of the named command's own code.
    Computed(String),
    Fails,
}

/// A word that names a method, and the class it names it on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WorkspaceMethodWord {
    pub class: String,
    pub start: u32,
    pub end: u32,
    /// Whether `my` runs the method, which reaches an unexported one too.
    pub internal: bool,
    /// Whether a callback runs the method on the object of the enclosing
    /// method, as `after idle [list [self] m]` does.
    pub self_callback: bool,
}

impl WorkspaceMethodWord {
    fn new(class: String, span: Span) -> Self {
        Self {
            class,
            start: span.start(),
            end: span.end(),
            internal: false,
            self_callback: false,
        }
    }

    #[must_use]
    pub fn span(&self) -> Span {
        Span::new(self.start, self.end)
    }
}

#[derive(Clone, Copy)]
struct Query<'a> {
    method: &'a str,
    known: &'a WorkspaceCommands,
    /// The class of each object command the document creates.
    objects: &'a HashMap<String, String>,
}

/// The `[CLS word ...] m` call whose `m` holds `cursor`, for a manufacturer
/// `word`.
#[must_use]
pub fn constructor_call_at(
    analysis: &AnalysisResult,
    source: &str,
    cursor: u32,
) -> Option<SegmentedCommand> {
    let scan = NamedScan::new(analysis, source)?;
    let mut found = None;
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            let on_selector = sole_token(command, 1).is_some_and(|selector| {
                selector.span.start() <= cursor && cursor <= selector.span.end()
            });
            if on_selector
                && sole_token(command, 0)
                    .and_then(|receiver| scan.sole_substitution(receiver))
                    .and_then(|inner| inner.texts.get(1).cloned())
                    .is_some_and(|word| scan.registry.is_manufacturer_method(&word))
            {
                found = Some(command.clone());
            }
            found.is_some()
        },
    );
    found
}

/// What the receiver of such a call is, given the commands of the workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConstructedReceiver {
    /// A new instance of the class.
    Instance(String),
    /// Whatever a procedure, or the class's own `new`, returns.
    Computed,
    /// The workspace does not say which command runs.
    Unknown,
}

#[must_use]
pub fn constructed_receiver(
    analysis: &AnalysisResult,
    source: &str,
    call: &SegmentedCommand,
    known: &WorkspaceCommands,
) -> ConstructedReceiver {
    let made = NamedScan::new(analysis, source)
        .and_then(|scan| scan.constructed(sole_token(call, 0)?, known));
    match made {
        Some(Constructed::Instance(class)) => ConstructedReceiver::Instance(class),
        Some(Constructed::Computed(_) | Constructed::Fails) => ConstructedReceiver::Computed,
        None => ConstructedReceiver::Unknown,
    }
}

/// Every such word for `method` in one document.
#[must_use]
pub fn workspace_method_words(
    analysis: &AnalysisResult,
    source: &str,
    method: &str,
    known: &WorkspaceCommands,
) -> WorkspaceMethodWords {
    let mut words = WorkspaceMethodWords::default();
    let Some(scan) = NamedScan::new(analysis, source) else {
        return words;
    };
    let objects = scan.created_objects(known);
    let query = Query {
        method,
        known,
        objects: &objects,
    };
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            words.named.extend(scan.defined_words(command, query));
            scan.instance_call(command, 0, query, &mut words);
            words.named.extend(scan.own_call(command, 0, method));
            for (prefix, receiver) in scan.callback_prefixes(command) {
                scan.instance_call(&prefix, receiver, query, &mut words);
                let own = scan.own_call(&prefix, receiver, method);
                words.named.extend(own.map(|word| WorkspaceMethodWord {
                    self_callback: !word.internal,
                    ..word
                }));
            }
            false
        },
    );
    words.named.sort_unstable();
    words.named.dedup();
    words
}

/// The class a procedure or method makes an instance of, by the name of the
/// procedure or method; no class where its body does anything but return a new
/// object.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MadeInstances {
    pub procedures: Vec<(String, Option<String>)>,
    pub methods: Vec<(String, Option<String>)>,
}

/// What the procedures and methods of one document make.
#[must_use]
pub fn made_instances(
    analysis: &AnalysisResult,
    source: &str,
    known: &WorkspaceCommands,
) -> MadeInstances {
    let scan = NamedScan::new(analysis, source);
    let made = |body: Span| scan.as_ref()?.made_instance(body, known);
    let procedures = analysis
        .all_procs
        .values()
        .chain(analysis.superseded_procs.values().flatten())
        .map(|procedure| (procedure.qualified_name.clone(), made(procedure.body_span)))
        .collect();
    let classes = analysis
        .all_classes
        .values()
        .chain(analysis.superseded_classes.values().flatten())
        .chain(analysis.external_class_contributions.values());
    let complete = classes.clone().all(|class| !class.member_set_incomplete);
    let mut methods: Vec<(String, Option<String>)> = classes
        .flat_map(|class| class.methods.iter().chain(&class.class_methods))
        .chain(
            analysis
                .object_methods
                .values()
                .flatten()
                .map(|record| (&record.def.name, &record.def)),
        )
        .map(|(name, method)| (name.clone(), made(method.body_span)))
        .collect();
    let mut recorded: HashMap<String, usize> = HashMap::new();
    for (name, _) in &methods {
        *recorded.entry(name.clone()).or_default() += 1;
    }
    // A class keeps one body for each name, so a second declaration of the
    // name leaves the first unread.
    for (name, class) in &mut methods {
        let written = scan.as_ref().map(|scan| scan.may_declare(source, 0, name));
        if !complete || recorded.get(name).copied() != written {
            *class = None;
        }
    }
    MadeInstances {
        procedures,
        methods,
    }
}

/// The class of the workspace whose instance, or whose own command, `command`
/// calls.
#[must_use]
pub fn workspace_dispatch_at_command(
    analysis: &AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
    known: &WorkspaceCommands,
) -> Option<(String, MemberSide)> {
    let scan = NamedScan::new(analysis, source)?;
    let head = sole_token(command, 0)?;
    if let Some(class) = scan.workspace_class(head, known) {
        return Some((class, MemberSide::ClassObject));
    }
    let query = Query {
        method: "",
        known,
        objects: &scan.created_objects(known),
    };
    Some((scan.instance_class(head, query)?, MemberSide::Instance))
}

/// The word after a command's first one that holds `cursor`, in a callback
/// too: the method, where the command is an object.
#[must_use]
pub fn selector_at(analysis: &AnalysisResult, source: &str, cursor: u32) -> Option<String> {
    let scan = NamedScan::new(analysis, source)?;
    let mut selector = None;
    let mut select = |command: &SegmentedCommand, word: usize| {
        let on_selector = sole_token(command, word)
            .is_some_and(|word| word.span.start() <= cursor && cursor <= word.span.end());
        if on_selector {
            selector = command.texts.get(word).cloned();
        }
    };
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            select(command, 1);
            for (prefix, receiver) in scan.callback_prefixes(command) {
                select(&prefix, receiver + 1);
            }
            false
        },
    );
    selector
}

/// Each `CLS method` call of one document, with the class of the workspace that
/// `CLS` names there.
#[must_use]
pub fn class_object_calls(
    analysis: &AnalysisResult,
    source: &str,
    method: &str,
    known: &WorkspaceCommands,
) -> Vec<WorkspaceMethodWord> {
    let mut calls = Vec::new();
    let Some(scan) = NamedScan::new(analysis, source) else {
        return calls;
    };
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            if command.texts.get(1).map(String::as_str) == Some(method)
                && let Some((head, selector)) = sole_token(command, 0).zip(sole_token(command, 1))
                && let Some(class) = scan.workspace_class(head, known)
            {
                calls.push(WorkspaceMethodWord::new(class, selector.span));
            }
            false
        },
    );
    calls
}

impl NamedScan<'_, '_> {
    /// How many commands of a script and the scripts in it may declare the
    /// member `name`: they write it with another word after it.
    fn may_declare(&self, script: &str, start: u32, name: &str) -> usize {
        segment_commands_with_offset_and_config(script, start, self.config.nested())
            .iter()
            .map(|command| self.may_declare_in(command, name))
            .sum()
    }

    fn may_declare_in(&self, command: &SegmentedCommand, name: &str) -> usize {
        let words = &command.texts;
        let own = words.iter().skip(1).rev().skip(1).any(|word| word == name);
        let nested = words.iter().enumerate().filter_map(|(index, text)| {
            let token = sole_token(command, index).filter(|_| text.contains(name))?;
            if let Some((start, body)) = self.braced_text(token, text) {
                return Some(self.may_declare(body, start, name));
            }
            Some(self.may_declare_in(&self.sole_substitution(token)?, name))
        });
        usize::from(own) + nested.sum::<usize>()
    }

    /// The class of the object that a body of one `return [CLS new ...]`
    /// returns.
    fn made_instance(&self, body: Span, known: &WorkspaceCommands) -> Option<String> {
        match self.constructed(self.returned_word(body)?, known)? {
            Constructed::Instance(class) => Some(class),
            Constructed::Computed(_) | Constructed::Fails => None,
        }
    }

    /// The objects of `CLS create name`, by qualified command name. A name
    /// given to objects of two classes is left out.
    fn created_objects(&self, known: &WorkspaceCommands) -> HashMap<String, String> {
        let mut classes: HashMap<String, Option<String>> = HashMap::new();
        tcl_ide_model::executable_regions::visit_analysis_executable_commands(
            self.source,
            self.analysis,
            &mut |command, _, _| {
                if let Some((name, class)) = self.created_object(command, known) {
                    classes
                        .entry(name)
                        .and_modify(|held| {
                            if held.as_ref() != Some(&class) {
                                *held = None;
                            }
                        })
                        .or_insert(Some(class));
                }
                false
            },
        );
        classes
            .into_iter()
            .filter_map(|(name, class)| Some((name, class?)))
            .collect()
    }

    fn created_object(
        &self,
        command: &SegmentedCommand,
        known: &WorkspaceCommands,
    ) -> Option<(String, String)> {
        let word = command.texts.get(1)?;
        let place = self.registry.uniform_manufacturer_names_instance_at(word)?;
        let name = sole_token(command, place + 1).filter(|name| name.kind == TokenType::Esc)?;
        let class = self.workspace_class(sole_token(command, 0)?, known)?;
        if known.replaced.contains(&class, word) {
            return None;
        }
        let namespace = namespace_context_at(
            &self.analysis.global_scope,
            name.span.start(),
            &self.analysis.namespace_overrides,
        );
        Some((naming::qualify(&namespace, self.text(name)?), class))
    }

    fn defined_words(
        &self,
        command: &SegmentedCommand,
        query: Query<'_>,
    ) -> Vec<WorkspaceMethodWord> {
        let words = || {
            let grammar = self
                .registry
                .member_definition_grammar(command.texts.first()?)?;
            let class = self.workspace_class(sole_token(command, 1)?, query.known)?;
            Some((class, self.defined_member_words(grammar, command)?))
        };
        words().map_or_default(|(class, words)| {
            words
                .into_iter()
                .filter(|(name, _)| name == query.method)
                .map(|(_, span)| WorkspaceMethodWord::new(class.clone(), span))
                .collect()
        })
    }

    fn instance_call(
        &self,
        command: &SegmentedCommand,
        receiver: usize,
        query: Query<'_>,
        words: &mut WorkspaceMethodWords,
    ) {
        let Some((token, selector)) =
            sole_token(command, receiver).zip(sole_token(command, receiver + 1))
        else {
            return;
        };
        if !matches!(selector.kind, TokenType::Esc | TokenType::Str)
            || command.texts.get(receiver + 1).map(String::as_str) != Some(query.method)
        {
            return;
        }
        match self.constructed(token, query.known) {
            Some(Constructed::Computed(maker)) => {
                words.elsewhere.push(selector.span);
                if query.known.unrelated.contains(&maker) {
                    words.unrelated.push(selector.span);
                }
            }
            Some(Constructed::Fails) => {
                words.elsewhere.push(selector.span);
                words.unrelated.push(selector.span);
            }
            Some(Constructed::Instance(_)) | None => {
                if let Some(class) = self.instance_class(token, query)
                    && !self.object_overrides(token, query.method)
                {
                    words
                        .named
                        .push(WorkspaceMethodWord::new(class, selector.span));
                }
            }
        }
    }

    /// `my m` or `[self] m` in an instance method.
    fn own_call(
        &self,
        prefix: &SegmentedCommand,
        receiver: usize,
        method: &str,
    ) -> Option<WorkspaceMethodWord> {
        let (token, selector) =
            sole_token(prefix, receiver).zip(sole_token(prefix, receiver + 1))?;
        if prefix.texts.get(receiver + 1).map(String::as_str) != Some(method)
            || self.object_overrides(token, method)
        {
            return None;
        }
        let offset = token.span.start();
        let internal = match token.kind {
            TokenType::Esc => {
                let keyword = self.registry.method_dispatch_keyword(self.text(token)?);
                (keyword == Some(MethodDispatchKind::SelfDispatch)).then_some(true)?
            }
            TokenType::Cmd => {
                let inner = self.sole_substitution(token)?;
                let words: Vec<&str> = inner.texts.iter().skip(1).map(String::as_str).collect();
                (literal_through(&inner, words.len())
                    && words.len() <= 1
                    && self
                        .registry
                        .is_self_receiver_call(inner.texts.first()?, words.first().copied()))
                .then_some(false)?
            }
            _ => return None,
        };
        let object = self.enclosing_object(offset)?;
        (object.side == MemberSide::Instance).then(|| WorkspaceMethodWord {
            internal,
            ..WorkspaceMethodWord::new(object.class.qualified_name.clone(), selector.span)
        })
    }

    /// What the constructor-shaped substitution `token` returns.
    fn constructed(&self, token: Token, known: &WorkspaceCommands) -> Option<Constructed> {
        let inner = self.sole_substitution(token)?;
        let word = inner.texts.get(1).filter(|_| literal_through(&inner, 1))?;
        let maker = self.workspace_command(sole_token(&inner, 0)?, known)?;
        let manufacturer = self.registry.is_manufacturer_method(word);
        if !self.is_class(&maker, known) {
            return (manufacturer && known.procedures.contains(&maker))
                .then_some(Constructed::Computed(maker));
        }
        if manufacturer {
            let fails = known.replaced.fails(&maker, word);
            return Some(if fails && !known.methods.contains("unknown") {
                Constructed::Fails
            } else if known.replaced.contains(&maker, word) {
                Constructed::Computed(maker)
            } else {
                Constructed::Instance(maker)
            });
        }
        let answered = known.methods.contains(word) || known.methods.contains("unknown");
        let builtin = tcl_registry::definer::tcloo_grammar().is_none_or(|grammar| {
            grammar
                .builtin_object_method(word, tcl_registry::definer::MethodReach::SelfDispatch)
                .is_some()
        });
        (!answered && !builtin && known.classes.contains(&maker)).then_some(Constructed::Fails)
    }

    fn instance_class(&self, token: Token, query: Query<'_>) -> Option<String> {
        match token.kind {
            TokenType::Var => {
                let name = whole_variable(self.text(token)?, self.config)?;
                let offset = token.span.start();
                if let Some(class) = self.variable_class(name, offset) {
                    return Some(class.clone());
                }
                let mut stored = self
                    .stored_substitutions(name, offset)?
                    .into_iter()
                    .map(|value| self.instance_class(value, query));
                let class = stored.next()??;
                stored
                    .all(|other| other.as_ref() == Some(&class))
                    .then_some(class)
            }
            TokenType::Esc => {
                let (word, offset) = (self.text(token)?, token.span.start());
                let Some(command) = self.command_name(word, offset) else {
                    let namespace = namespace_context_at(
                        &self.analysis.global_scope,
                        offset,
                        &self.analysis.namespace_overrides,
                    );
                    return naming::command_resolution_candidates_from_namespace_keys::<&str>(
                        &namespace,
                        &[],
                        word,
                    )
                    .iter()
                    .find_map(|name| query.objects.get(name))
                    .cloned();
                };
                let mut created = self
                    .analysis
                    .instance_command_bindings
                    .iter()
                    .filter(|binding| binding.qualified_name == command)
                    .map(|binding| &binding.class_q);
                let class = created.next()?;
                created
                    .all(|other| other == class)
                    .then(|| self.copy_source(class).to_owned())
            }
            TokenType::Cmd => match self.constructed(token, query.known)? {
                Constructed::Instance(class) => Some(class),
                Constructed::Computed(_) | Constructed::Fails => None,
            },
            _ => None,
        }
    }

    fn workspace_class(&self, token: Token, known: &WorkspaceCommands) -> Option<String> {
        self.workspace_command(token, known)
            .filter(|name| self.is_class(name, known))
    }

    fn is_class(&self, name: &str, known: &WorkspaceCommands) -> bool {
        known.classes.contains(name) || self.analysis.all_classes.contains_key(name)
    }

    /// The command a word names: the first command of the workspace on the
    /// word's lookup path, with this document's imports, renames and aliases
    /// applied.
    fn workspace_command(&self, token: Token, known: &WorkspaceCommands) -> Option<String> {
        if token.kind != TokenType::Esc {
            return None;
        }
        let (word, offset) = (self.text(token)?, token.span.start());
        let analysis = self.analysis;
        let namespace = namespace_context_at(
            &analysis.global_scope,
            offset,
            &analysis.namespace_overrides,
        );
        let path = analysis
            .namespace_paths
            .get(&namespace)
            .map_or(&[][..], Vec::as_slice);
        let candidates =
            naming::command_resolution_candidates_from_namespace_keys(&namespace, path, word);
        let nearest = candidates.iter().position(|name| {
            known.classes.contains(name)
                || known.procedures.contains(name)
                || self.imported_class(name, offset, known).is_some()
        });
        let source = |name: &String| {
            self.imported_class(name, offset, known)
                .unwrap_or_else(|| name.clone())
        };
        let own = self.command_name(word, offset);
        let own_place = own
            .as_ref()
            .and_then(|name| candidates.iter().position(|candidate| candidate == name));
        let unmoved = nearest.filter(|&nearest| !self.retargeted(&candidates[..=nearest], offset));
        match (own, own_place, unmoved) {
            // Another file fills a name that is tried before this one.
            (Some(_), Some(own), Some(nearest)) if nearest < own => {
                Some(source(&candidates[nearest]))
            }
            (Some(name), ..) => Some(name),
            (None, _, Some(nearest)) => Some(source(&candidates[nearest])),
            (None, ..) => None,
        }
    }

    /// The class of another file that an import of this document, in effect at
    /// `offset`, makes callable as `name`.
    fn imported_class(&self, name: &str, offset: u32, known: &WorkspaceCommands) -> Option<String> {
        let (holder, tail) = naming::key_holder_and_tail(name);
        let holder = if holder.is_empty() { "::" } else { holder };
        self.analysis
            .namespace_imports
            .iter()
            .filter(|import| {
                import.ns == holder && in_effect(self.analysis, import.range.start(), offset)
            })
            .filter_map(|import| import.source.as_ref())
            .filter(|source| {
                glob::string_match(&source.tail_pattern, tail)
                    && !self.forgotten(holder, &source.namespace, tail, offset)
            })
            .map(|source| naming::qualify(&source.namespace, tail))
            .find(|class| known.classes.contains(class) && known.exported.contains(class))
    }

    /// Whether this document renamed, aliased or deleted one of `names`.
    fn retargeted(&self, names: &[String], offset: u32) -> bool {
        names.iter().any(|name| {
            self.prepends_arguments(name, offset)
                || self.renamed_away(name, offset)
                || command_indirection(self.analysis, name, offset).is_some()
        })
    }
}
