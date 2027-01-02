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

//! The program a rename works on, and what it renames.

use std::cell::{LazyCell, OnceCell};
use std::collections::{HashMap, HashSet};

use tcl_compiler::analyser::class_hierarchy::{ClassHierarchy, build_class_hierarchy};
use tcl_compiler::analyser::program_objects::is_in_this_document;
use tcl_compiler::analyser::types::EnsembleTable;
use tcl_compiler::analyser::{ClassDef, MethodDef, ProcDef};
use tcl_compiler::naming::is_dynamic_word;
use tcl_compiler::segmenter::SegmentedCommand;
use tcl_lexer::{LineIndex, Span, TokenType};
use tcl_registry::definer::{
    DefinitionBodyGrammar, MemberEffect, MemberKind, MemberReceiver, MemberSpec,
    TclOoDefinitionSide,
};
use tcl_registry::{CommandRegistry, Traits};
use tcl_syntax::naming::key_tail;

use super::RenamedDocument;
use super::leftovers::CODE;
use super::ordinary::Cell;
use crate::definition::{MethodBucket, byte_offset_at, is_self_dispatch_keyword};
use crate::instance_variables::Holder;
use crate::member_sites::Document;

/// One file with its commands.
pub(super) struct File<'a> {
    pub(super) uri: &'a str,
    pub(super) document: Document<'a>,
    pub(super) edits: Vec<Span>,
    pub(super) statements: Vec<Statement>,
    pub(super) elsewhere: OnceCell<Elsewhere>,
    /// Where each namespace looks for commands, from every file.
    paths: HashMap<String, Vec<String>>,
}

/// The words of a file that run as scripts somewhere else.
pub(super) struct Elsewhere {
    /// In a namespace that the analysis doesn't see.
    pub(super) namespaces: Vec<Span>,
    /// In another interpreter.
    pub(super) children: Vec<Span>,
}

/// What a check asks for each place, and only the whole program answers.
#[derive(Default)]
pub(super) struct Answers {
    /// The commands that make interpreters.
    pub(super) makers: OnceCell<Vec<String>>,
    /// The last parts of the names of all aliases.
    pub(super) aliases: OnceCell<HashSet<String>>,
    pub(super) asks_for_the_parameter: OnceCell<bool>,
    pub(super) runs_a_value_elsewhere: OnceCell<bool>,
}

/// Gives each file the `namespace path` of every other one.
fn join_paths(files: &mut [File<'_>]) {
    let all: Vec<_> = files.iter().map(|file| file.paths.clone()).collect();
    for (index, file) in files.iter_mut().enumerate() {
        let others = all.iter().enumerate().filter(|(other, _)| *other != index);
        for (namespace, path) in others.flat_map(|(_, paths)| paths) {
            let known = file.paths.entry(namespace.clone()).or_default();
            known.extend(path.iter().cloned());
        }
    }
}

/// Gives a command that comes from a `namespace import` of a package its whole
/// name, by which the registry knows it: `test` is `tcltest::test`.
fn name_imported_commands(files: &mut [File<'_>]) {
    let imports: Vec<(String, String)> = files
        .iter()
        .flat_map(|file| &file.document.analysis.namespace_imports)
        .map(|import| {
            (
                tcl_syntax::naming::qualify("::", &import.ns),
                import.pattern.clone(),
            )
        })
        .collect();
    let own: HashSet<String> = files
        .iter()
        .flat_map(|file| file.document.analysis.all_procs.keys())
        .map(|name| tcl_syntax::naming::key_tail(name).to_owned())
        .collect();
    let mut packages: HashMap<String, Option<String>> = HashMap::new();
    for file in files {
        let File {
            document,
            statements,
            ..
        } = file;
        let (analysis, registry) = (document.analysis, document.registry);
        for statement in statements {
            let command = &mut statement.command;
            let head = command.name();
            if head.contains("::")
                || own.contains(head)
                || is_dynamic_word(head)
                || registry
                    .get(head)
                    .is_some_and(|spec| spec.required_package.is_none())
            {
                continue;
            }
            let here = LazyCell::new(|| {
                crate::definition::namespace_context_at(
                    &analysis.global_scope,
                    command.span.start(),
                    &analysis.namespace_overrides,
                )
            });
            let known = (imports.iter())
                .filter_map(|(namespace, pattern)| {
                    let name = tcl_cmd_core::namespace::imported_command_candidate(pattern, head)?;
                    (namespace == "::" || *namespace == *here).then_some(name)
                })
                .map(|name| name.trim_start_matches("::").to_owned())
                .find(|name| registry.get(name).is_some());
            // The file that loads this one can hold the import.
            statement.is_a_guess = known.is_none();
            let known = known.or_else(|| {
                let of_package = packages
                    .entry(head.to_owned())
                    .or_insert_with(|| code_command_of_a_package(registry, head));
                of_package.clone()
            });
            if let Some(name) = known {
                command.texts[0] = name;
            }
        }
    }
}

/// A word in braces is one fragment. `$$x` begins with a fragment of the same
/// kind, its first `$`, but its value is computed.
fn tell_a_dollar_from_braces(command: &mut SegmentedCommand) {
    for (word, fragments) in command.argv.iter_mut().zip(&command.word_fragments) {
        if word.kind == TokenType::Str && fragments.len() > 1 {
            word.kind = TokenType::Esc;
        }
    }
}

/// The command of a package that an unknown `name` can be, if it takes code:
/// `tcltest::test` for `test`.
fn code_command_of_a_package(registry: &CommandRegistry, name: &str) -> Option<String> {
    registry
        .command_names()
        .filter(|known| known.contains("::") && tcl_syntax::naming::key_tail(known) == name)
        .filter(|known| {
            let mut roles = CODE.iter();
            roles.any(|role| registry.may_have_arg_role(known, *role))
        })
        .min()
        .map(str::to_owned)
}

/// A command, or one statement of a class or object definition.
pub(super) struct Statement {
    pub(super) command: SegmentedCommand,
    pub(super) definition: Option<Definition>,
    /// Whether its command is only taken for one of a package, because the
    /// program doesn't show where the name comes from.
    pub(super) is_a_guess: bool,
}

/// Where a definition statement stands.
#[derive(Clone)]
pub(super) struct Definition {
    /// The index of the statement's own first word, behind `oo::define C` and
    /// wrappers such as `private`.
    pub(super) at: usize,
    pub(super) member: Option<&'static MemberSpec>,
    /// The class that is defined, or the class of the object. `None` when
    /// nothing proves it.
    pub(super) class_q: Option<String>,
    pub(super) side: MethodBucket,
}

impl Definition {
    /// Whether the word is an argument that a forwarded method gives to its
    /// command: `forward m cmd word`, but not the method in `forward m my word`.
    pub(super) fn passes(&self, command: &SegmentedCommand, word: usize) -> bool {
        let Some(MemberEffect::Forward { prefix_slot, .. }) =
            self.member.map(|member| member.effect)
        else {
            return false;
        };
        let prefix = self.at + 1 + usize::from(prefix_slot);
        let calls_itself = command
            .texts
            .get(prefix)
            .is_some_and(|head| is_self_dispatch_keyword(head));
        word > prefix && !(calls_itself && word == prefix + 1)
    }
}

/// What a rename changes the name of.
pub(super) struct Target {
    pub(super) name: String,
    pub(super) kind: Kind,
}

impl Target {
    /// The classes whose method or property gets another name.
    pub(super) fn classes(&self) -> &[String] {
        match &self.kind {
            Kind::Method(Family { classes, .. }) | Kind::Property(classes) => classes,
            _ => &[],
        }
    }
}

pub(super) enum Kind {
    Class(String),
    Procedure(String),
    Namespace(String),
    /// A variable of no class.
    Cell(Cell),
    Method(Family),
    Property(Vec<String>),
    Variable(Variable),
}

impl Kind {
    /// The classes of classes whose instance method gets another name.
    pub(super) fn makers(
        &self,
        hierarchy: &ClassHierarchy,
        registry: &CommandRegistry,
    ) -> Vec<String> {
        let Self::Method(family) = self else {
            return Vec::new();
        };
        let makes_classes = |class: &String| {
            (hierarchy.mro_or_self(class).iter())
                .filter_map(|class| registry.get(class.trim_start_matches("::")))
                .any(|spec| spec.traits.contains(Traits::IS_OO_METACLASS))
        };
        let of_instances = family.bucket == MethodBucket::Instance;
        (family.classes.iter())
            .filter(|class| of_instances && makes_classes(class))
            .cloned()
            .collect()
    }

    pub(super) fn named_by(&self) -> Vec<String> {
        let tail = |class: &String| tcl_syntax::naming::key_tail(class).to_owned();
        match self {
            Self::Class(name)
            | Self::Procedure(name)
            | Self::Namespace(name)
            | Self::Cell(Cell::Shared(name)) => {
                let written = name.trim_start_matches("::");
                let in_namespace = written.contains("::");
                in_namespace
                    .then(|| written.to_owned())
                    .into_iter()
                    .collect()
            }
            Self::Cell(Cell::Local { .. }) => Vec::new(),
            Self::Method(Family { classes, .. })
            | Self::Property(classes)
            | Self::Variable(Variable { classes, .. }) => classes.iter().map(tail).collect(),
        }
    }
}

/// The classes whose method a rename changes.
pub(super) struct Family {
    pub(super) classes: Vec<String>,
    pub(super) bucket: MethodBucket,
    /// The command name of the one object that has the method.
    pub(super) object: Option<String>,
}

/// An instance variable, or a class's own variable.
pub(super) struct Variable {
    pub(super) classes: Vec<String>,
    pub(super) holder: Holder,
    /// The definitions of the one object that has it. Empty for a variable
    /// that a class declares.
    pub(super) of_object: Vec<Span>,
}

pub(super) struct Program<'a> {
    pub(super) files: Vec<File<'a>>,
    pub(super) hierarchy: ClassHierarchy,
    pub(super) target: Target,
    pub(super) answers: Answers,
    /// Whether someone still waits for the answer.
    is_wanted: &'a dyn Fn() -> bool,
    /// Whether a list grew too long to go on.
    pub(super) is_too_large: std::cell::Cell<bool>,
}

impl<'a> Program<'a> {
    /// What the edits rename, and the classes of classes among its classes.
    pub(super) fn renamed(documents: &[RenamedDocument<'a>]) -> Option<(Target, Vec<String>)> {
        let files = File::of(documents);
        let hierarchy = build_class_hierarchy(joined_classes(&files));
        let target = Target::in_any(&files)?.complete(&files, &hierarchy);
        let registry = files.first()?.document.registry;
        let makers = target.kind.makers(&hierarchy, registry);
        Some((target, makers))
    }

    pub(super) fn of(
        documents: &[RenamedDocument<'a>],
        goes_on: &'a dyn Fn() -> bool,
    ) -> Option<Self> {
        let mut files = File::of(documents);
        let target = Target::in_any(&files)?;
        let hierarchy = build_class_hierarchy(joined_classes(&files));
        let target = target.complete(&files, &hierarchy);
        for file in files.iter_mut().take_while(|_| goes_on()) {
            file.statements = file.read_statements();
        }
        name_imported_commands(&mut files);
        join_paths(&mut files);
        Some(Self {
            files,
            hierarchy,
            target,
            answers: Answers::default(),
            is_wanted: goes_on,
            is_too_large: std::cell::Cell::new(false),
        })
    }

    pub(super) fn goes_on(&self) -> bool {
        !self.is_too_large.get() && (self.is_wanted)()
    }

    /// The statements of `file`, as long as the check goes on.
    pub(super) fn statements<'f>(
        &'f self,
        file: &'f File<'a>,
    ) -> impl Iterator<Item = &'f Statement> {
        file.statements.iter().take_while(|_| self.goes_on())
    }

    pub(super) fn class(&self, class_q: &str) -> Option<&ClassDef> {
        self.hierarchy.classes.get(class_q)
    }

    /// Whether one object can have both classes.
    pub(super) fn related(&self, a: &str, b: &str) -> bool {
        let one_has_both = self.hierarchy.classes.keys().any(|class| {
            let line = self.hierarchy.mro_or_self(class);
            line.iter().any(|known| known == a) && line.iter().any(|known| known == b)
        });
        one_has_both
            || self.has_computed_name(a) && self.may_have_another_name(b)
            || self.has_computed_name(b) && self.may_have_another_name(a)
    }

    fn has_computed_name(&self, class_q: &str) -> bool {
        is_dynamic_word(class_q) || self.class(class_q).is_some_and(ClassDef::is_computed)
    }

    /// Whether a class of the program whose name is computed can be `class_q`
    /// or one of its ancestors.
    fn may_have_another_name(&self, class_q: &str) -> bool {
        self.has_computed_name(class_q)
            || self
                .hierarchy
                .mro_or_self(class_q)
                .iter()
                .any(|name| self.class(name).is_none() && !self.is_language_class(name))
    }

    pub(super) fn is_language_class(&self, class_q: &str) -> bool {
        self.files.iter().any(|file| {
            let registry = file.document.registry;
            registry.get(class_q.trim_start_matches("::")).is_some()
        })
    }

    /// Whether something else than the renamed method or property answers to
    /// its name.
    pub(super) fn has_other_answers(&self) -> bool {
        if let Kind::Property(classes) = &self.target.kind {
            return self.hierarchy.classes.iter().any(|(class_q, class)| {
                let has = class.properties.contains_key(&self.target.name);
                has && !classes.contains(class_q) || class.is_computed()
            });
        }
        let Kind::Method(family) = &self.target.kind else {
            return false;
        };
        let name = &self.target.name;
        self.files.iter().any(|file| {
            let analysis = file.document.analysis;
            let of_objects = analysis.object_methods.values().flatten();
            of_objects
                .filter(|record| record.def.name == *name)
                .any(|record| !file.is_edited(record.def.name_span))
        }) || self.has_ensemble_command(name)
            || self.has_empty_results() && self.runs_unresolved()
            || self.hierarchy.classes.iter().any(|(class_q, class)| {
                let has = |name: &str| {
                    class.methods.contains_key(name) || class.class_methods.contains_key(name)
                };
                let answers = has(name) || has("unknown");
                answers && !family.classes.contains(class_q) || class.is_computed()
            })
    }

    /// Whether a procedure or method can return an empty value.
    pub(super) fn has_empty_results(&self) -> bool {
        let mut files = self.files.iter();
        files.any(|file| {
            let facts = &file.document.analysis.object_handle_facts;
            !facts.returns_nothing.is_empty()
        })
    }

    fn runs_unresolved(&self) -> bool {
        let mut files = self.files.iter();
        files.any(|file| file.document.analysis.object_handle_facts.runs_unresolved)
    }

    /// Whether the rename changes a call that an object makes on itself: in
    /// `my m`, or in `forward other my m`.
    pub(super) fn edits_a_call_on_itself(&self) -> bool {
        self.files.iter().any(|file| {
            file.edits.iter().any(|edit| {
                file.statement_at(edit.start())
                    .and_then(|(statement, word)| statement.command.texts.get(word.checked_sub(1)?))
                    .is_some_and(|object| {
                        let registry = file.document.registry;
                        is_self_dispatch_keyword(object)
                            || registry.dispatches_on_class_of_object(object)
                    })
            })
        })
    }

    /// Whether `word` names a command that is no object or class.
    pub(super) fn is_command(&self, word: &str) -> bool {
        let tail = key_tail(word);
        let is_known = |name: &String| key_tail(name) == tail;
        !tail.is_empty()
            && !is_dynamic_word(word)
            && self.files.iter().any(|file| {
                let analysis = file.document.analysis;
                file.document.registry.get(word).is_some()
                    || analysis.all_procs.keys().any(is_known)
                    || analysis.command_aliases.keys().any(is_known)
                    || analysis
                        .ensembles
                        .iter()
                        .any(|record| is_known(&record.ensemble))
            })
    }

    /// Whether an ensemble has the subcommand `name`, or can have it.
    fn has_ensemble_command(&self, name: &str) -> bool {
        let analyses = || self.files.iter().map(|file| file.document.analysis);
        analyses()
            .flat_map(|analysis| &analysis.ensembles)
            .any(|record| match &record.table {
                EnsembleTable::Exports(namespace) => {
                    let command = format!("{}::{name}", namespace.trim_end_matches(':'));
                    analyses().any(|analysis| analysis.all_procs.contains_key(&command))
                }
                EnsembleTable::Explicit(commands) => {
                    commands.is_empty() || commands.iter().any(|(known, _)| known == name)
                }
            })
    }

    /// Whether an object of `class_q` can have one of `classes`. An empty name
    /// is a class that nothing proves.
    pub(super) fn is_related(&self, class_q: &str, classes: &[String]) -> bool {
        classes
            .iter()
            .any(|class| class.is_empty() || self.related(class_q, class))
    }
}

/// One table with what all files say about the classes.
fn joined_classes(files: &[File<'_>]) -> HashMap<String, ClassDef> {
    let mut joined: HashMap<String, ClassDef> = HashMap::new();
    for class in files
        .iter()
        .flat_map(|file| file.document.analysis.all_classes.values())
    {
        let Some(known) = joined.get_mut(&class.qualified_name) else {
            joined.insert(class.qualified_name.clone(), class.clone());
            continue;
        };
        for (ours, theirs) in [
            (&mut known.superclasses, &class.superclasses),
            (&mut known.mixins, &class.mixins),
            (&mut known.variables, &class.variables),
        ] {
            let missing: Vec<String> = theirs
                .iter()
                .filter(|name| !ours.contains(name))
                .cloned()
                .collect();
            ours.extend(missing);
        }
        for (ours, theirs) in [
            (&mut known.methods, &class.methods),
            (&mut known.class_methods, &class.class_methods),
        ] {
            for (name, method) in theirs {
                ours.entry(name.clone()).or_insert_with(|| method.clone());
            }
        }
        for (name, property) in &class.properties {
            known
                .properties
                .entry(name.clone())
                .or_insert_with(|| property.clone());
        }
        known.exports.extend(class.exports.iter().cloned());
        known.unexports.extend(class.unexports.iter().cloned());
        known
            .class_exports
            .extend(class.class_exports.iter().cloned());
        known
            .class_unexports
            .extend(class.class_unexports.iter().cloned());
    }
    joined
}

impl Target {
    fn in_any(files: &[File<'_>]) -> Option<Self> {
        files
            .iter()
            .find_map(Self::of)
            .or_else(|| files.iter().find_map(File::used_class_target))
            .or_else(|| files.iter().find_map(File::called_method_target))
            .or_else(|| super::ordinary::target(files))
    }

    /// What the edits of `file` rename, if a definition in it says so.
    fn of(file: &File<'_>) -> Option<Self> {
        let analysis = file.document.analysis;
        // A rename of the namespace edits the front part of a qualified name.
        let edited = |span: Span| {
            is_in_this_document(span)
                && file
                    .edits
                    .iter()
                    .any(|edit| edit.start() < span.end() && span.end() <= edit.end() + 1)
        };
        // The table has no fixed order, and a rename can edit several classes.
        let mut classes: Vec<_> = analysis.all_classes.values().collect();
        classes.sort_unstable_by_key(|class| (class.name_span.start(), &class.qualified_name));
        for class in classes {
            if edited(class.name_span) {
                let kind = Kind::Class(class.qualified_name.clone());
                return Some(Self {
                    name: tcl_syntax::naming::key_tail(&class.qualified_name).to_owned(),
                    kind,
                });
            }
            for (table, bucket) in [
                (&class.methods, MethodBucket::Instance),
                (&class.class_methods, MethodBucket::Class),
            ] {
                if let Some(name) = declared_at(table, &edited) {
                    let kind = Kind::Method(Family {
                        classes: vec![class.qualified_name.clone()],
                        bucket,
                        object: None,
                    });
                    return Some(Self { name, kind });
                }
            }
            if let Some((name, _)) = class
                .properties
                .iter()
                .find(|(_, property)| edited(property.name_span))
            {
                return Some(Self {
                    name: name.clone(),
                    kind: Kind::Property(vec![class.qualified_name.clone()]),
                });
            }
        }
        file.object_method_target(&edited)
            .or_else(|| file.variable_target())
            .or_else(|| file.object_variable_target())
            .or_else(|| {
                let (qualified, _) = analysis
                    .all_procs
                    .iter()
                    .find(|(_, procedure)| edited(procedure.name_span))?;
                Some(Self {
                    name: tcl_syntax::naming::key_tail(qualified).to_owned(),
                    kind: Kind::Procedure(qualified.clone()),
                })
            })
    }

    /// Add the other classes that share the name.
    fn complete(mut self, files: &[File<'_>], hierarchy: &ClassHierarchy) -> Self {
        let name = &self.name;
        match &mut self.kind {
            Kind::Class(_) | Kind::Procedure(_) | Kind::Namespace(_) | Kind::Cell(_) => {}
            Kind::Method(family) => {
                for file in files {
                    for class in file.document.analysis.all_classes.values() {
                        let table = match family.bucket {
                            MethodBucket::Instance => &class.methods,
                            MethodBucket::Class => &class.class_methods,
                        };
                        let renamed = table.get(name).is_some_and(|method| {
                            is_in_this_document(method.name_span)
                                && file.is_edited(method.name_span)
                        });
                        if renamed && !family.classes.contains(&class.qualified_name) {
                            family.classes.push(class.qualified_name.clone());
                        }
                    }
                }
            }
            Kind::Variable(variable) if variable.holder != Holder::Object => {}
            Kind::Property(classes) => {
                for file in files {
                    let edited = file.document.analysis.all_classes.values().filter(|class| {
                        (class.properties.get(name)).is_some_and(|property| {
                            is_in_this_document(property.name_span)
                                && file.is_edited(property.name_span)
                        })
                    });
                    classes.extend(edited.map(|class| class.qualified_name.clone()));
                }
                add_related(classes, hierarchy);
            }
            Kind::Variable(Variable { classes, .. }) => {
                for file in files {
                    let words = crate::instance_variables::words_naming(file.document, name);
                    let edited = words
                        .iter()
                        .filter(|word| word.holder == Holder::Object && file.is_edited(word.span));
                    classes.extend(edited.map(|word| word.class_q.to_owned()));
                }
                add_related(classes, hierarchy);
            }
        }
        self
    }
}

/// Add the classes that one object can have together with one of `classes`.
fn add_related(classes: &mut Vec<String>, hierarchy: &ClassHierarchy) {
    let related: Vec<String> = hierarchy
        .classes
        .keys()
        .map(|class| hierarchy.mro_or_self(class))
        .filter(|line| line.iter().any(|class| classes.contains(class)))
        .flatten()
        .filter(|class| hierarchy.classes.contains_key(class))
        .collect();
    classes.extend(related);
    classes.sort_unstable();
    classes.dedup();
}

fn declared_at(
    table: &HashMap<String, MethodDef>,
    edited: &impl Fn(Span) -> bool,
) -> Option<String> {
    table
        .iter()
        .filter(|(_, method)| edited(method.name_span))
        .min_by_key(|(_, method)| method.name_span.start())
        .map(|(name, _)| name.clone())
}

impl<'a> File<'a> {
    /// The file with its statements.
    pub(super) fn read(document: &RenamedDocument<'a>) -> Self {
        let mut file = Self::alone(document);
        file.statements = file.read_statements();
        file
    }

    fn of(documents: &[RenamedDocument<'a>]) -> Vec<Self> {
        documents.iter().map(Self::alone).collect()
    }

    fn alone(document: &RenamedDocument<'a>) -> Self {
        let index = LineIndex::new(document.source);
        let offset = |line, character| byte_offset_at(&index, document.source, line, character);
        File {
            uri: document.uri,
            document: Document::new(document.source, document.dialect, document.analysis),
            edits: document
                .edits
                .iter()
                .map(|range| {
                    Span::new(
                        offset(range.start_line, range.start_character),
                        offset(range.end_line, range.end_character),
                    )
                })
                .collect(),
            statements: Vec::new(),
            elsewhere: OnceCell::new(),
            paths: document.analysis.namespace_paths.clone(),
        }
    }
}

impl File<'_> {
    /// Every procedure that the file defines, with those that a later
    /// definition replaces.
    pub(super) fn procedures(&self) -> impl Iterator<Item = &ProcDef> {
        let analysis = self.document.analysis;
        let replaced = analysis.superseded_procs.values().flatten();
        analysis.all_procs.values().chain(replaced)
    }

    pub(super) fn offset_at(&self, line: u32, character: u32) -> u32 {
        let source = self.document.source;
        byte_offset_at(&LineIndex::new(source), source, line, character)
    }

    pub(super) fn is_edited(&self, span: Span) -> bool {
        self.edits
            .iter()
            .any(|edit| edit.start() < span.end() && span.start() < edit.end())
    }

    pub(super) fn text(&self, span: Span) -> &str {
        self.document
            .source
            .get(span.start() as usize..span.end() as usize)
            .unwrap_or_default()
    }

    /// A class of another file that an edited word names.
    fn used_class_target(&self) -> Option<Target> {
        self.edits.iter().find_map(|edit| {
            let class_q = self.command_named(self.text(*edit), edit.start(), |name| {
                self.document.analysis.all_classes.contains_key(name)
            })?;
            Some(Target {
                name: tcl_syntax::naming::key_tail(&class_q).to_owned(),
                kind: Kind::Class(class_q),
            })
        })
    }

    /// A method that an edited call names and no edit declares.
    fn called_method_target(&self) -> Option<Target> {
        let hierarchy = self.document.analysis.class_hierarchy();
        self.document.commands().iter().find_map(|command| {
            let name = command.texts.get(1)?;
            let word = command.argv.get(1)?;
            if !self.is_edited(word.span) {
                return None;
            }
            let (class, _) = self
                .document
                .receiver(command.name(), command.span.start())?;
            hierarchy.mro_or_self(&class).into_iter().find_map(|class| {
                let known = self.document.analysis.all_classes.get(&class)?;
                let bucket = if known.methods.contains_key(name) {
                    MethodBucket::Instance
                } else if known.class_methods.contains_key(name) {
                    MethodBucket::Class
                } else {
                    return None;
                };
                Some(Target {
                    name: name.clone(),
                    kind: Kind::Method(Family {
                        classes: vec![class],
                        bucket,
                        object: None,
                    }),
                })
            })
        })
    }

    /// The first command that `word` at `offset` can find and that `exists`.
    pub(super) fn command_named(
        &self,
        word: &str,
        offset: u32,
        exists: impl Fn(&str) -> bool,
    ) -> Option<String> {
        let analysis = self.document.analysis;
        let namespace = crate::definition::namespace_context_at(
            &analysis.global_scope,
            offset,
            &analysis.namespace_overrides,
        );
        let path = self.paths.get(&namespace).map_or(&[][..], Vec::as_slice);
        tcl_syntax::naming::command_resolution_candidates(&namespace, path, word)
            .into_iter()
            .find(|name| exists(name))
    }

    /// A method that `oo::objdefine` gives to one object.
    fn object_method_target(&self, edited: &impl Fn(Span) -> bool) -> Option<Target> {
        let analysis = self.document.analysis;
        let (object, record) = analysis
            .object_methods
            .iter()
            .flat_map(|(object, records)| records.iter().map(move |record| (object, record)))
            .filter(|(_, record)| edited(record.def.name_span))
            .min_by_key(|(_, record)| record.def.name_span.start())?;
        let (class, bucket) = self
            .receiver_named(object, record.objdefine_offset)
            .unwrap_or_else(|| (String::new(), MethodBucket::Instance));
        Some(Target {
            name: record.def.name.clone(),
            kind: Kind::Method(Family {
                classes: vec![class],
                bucket,
                object: self
                    .document
                    .receiver(object, record.objdefine_offset)
                    .map(|_| object.clone()),
            }),
        })
    }

    /// The class of the object that `oo::objdefine` names, with or without a
    /// `$` in front.
    pub(super) fn receiver_named(
        &self,
        object: &str,
        offset: u32,
    ) -> Option<(String, MethodBucket)> {
        self.document
            .receiver(object, offset)
            .or_else(|| self.document.receiver(&format!("${object}"), offset))
            .or_else(|| {
                let classes = &self.document.analysis.all_classes;
                let class = self.command_named(object, offset, |name| classes.contains_key(name));
                class.map(|class| (class, MethodBucket::Class))
            })
    }

    /// An instance variable that one of the edits names in the code of a
    /// class.
    fn variable_target(&self) -> Option<Target> {
        let analysis = self.document.analysis;
        self.edits.iter().find_map(|edit| {
            let name = self.edited_name(*edit);
            let class_q = crate::definition::enclosing_class_at(analysis, edit.start())?;
            let words = crate::instance_variables::words_naming(self.document, &name);
            let word = words.iter().find(|word| self.is_edited(word.span));
            let declared = analysis
                .all_classes
                .get(class_q)
                .is_some_and(|class| class.variables.contains(&name));
            let is_parameter = || {
                self.is_parameter(*edit)
                    || crate::definition::lookup_var_in_scope_chain(
                        &analysis.global_scope,
                        edit.start(),
                        &name,
                        false,
                    )
                    .is_some_and(|variable| self.is_parameter(variable.definition_span))
            };
            let (class, holder) = match word {
                Some(word) => (word.class_q, word.holder),
                None if declared && !is_parameter() => (class_q, Holder::Object),
                None => return None,
            };
            Some(Target {
                name,
                kind: Kind::Variable(Variable {
                    classes: vec![class.to_owned()],
                    holder,
                    of_object: Vec::new(),
                }),
            })
        })
    }

    /// A variable that `oo::objdefine` declares for one object.
    fn object_variable_target(&self) -> Option<Target> {
        let edit = *self.edits.first()?;
        let name = self.edited_name(edit);
        let query = Some(self.document.dialect.surface_query());
        let definitions: Vec<_> = self
            .document
            .commands()
            .into_iter()
            .filter_map(|command| {
                let (grammar, statements) =
                    crate::member_sites::object_definition_statements(self.document, &command)?;
                let declares = statements.iter().any(|(statement, at)| {
                    let words = statement.texts.iter().skip(at + 1);
                    statement.texts.get(*at).is_some_and(|word| {
                        grammar
                            .tcloo_definition_member(word, TclOoDefinitionSide::Object, query)
                            .is_some_and(|member| member.all_args_var)
                    }) && words.into_iter().any(|word| *word == name)
                });
                Some((command, declares))
            })
            .collect();
        let object = definitions
            .iter()
            .find(|(command, _)| crate::member_sites::contains(command.span, edit.start()))?
            .0
            .texts
            .get(1)?;
        let of_object: Vec<&(SegmentedCommand, bool)> = definitions
            .iter()
            .filter(|(command, _)| command.texts.get(1) == Some(object))
            .collect();
        of_object
            .iter()
            .any(|(_, declares)| *declares)
            .then(|| Target {
                kind: Kind::Variable(Variable {
                    classes: Vec::new(),
                    holder: Holder::Object,
                    of_object: of_object.iter().map(|(command, _)| command.span).collect(),
                }),
                name,
            })
    }

    /// The variable that an edited word names.
    pub(super) fn edited_name(&self, edit: Span) -> String {
        tcl_syntax::naming::key_tail(
            self.text(edit)
                .trim_matches(|c: char| matches!(c, '$' | '{' | '}' | '"')),
        )
        .to_owned()
    }

    /// Whether `span` stands in the parameter list of a method.
    pub(super) fn is_parameter(&self, span: Span) -> bool {
        // A variable whose declaration is unknown stands at the start of the
        // body without a word.
        span.start() < span.end()
            && self.methods().any(|method| {
                method.name_span.end() <= span.start() && span.end() <= method.body_span.start()
            })
    }

    /// The methods, constructors and destructors of `class`.
    pub(super) fn methods_of(class: &ClassDef) -> impl Iterator<Item = &MethodDef> {
        class
            .methods
            .values()
            .chain(class.class_methods.values())
            .chain(&class.constructors)
            .chain(&class.destructor)
    }

    /// The methods, constructors and destructors that this file writes.
    pub(super) fn methods(&self) -> impl Iterator<Item = &MethodDef> {
        let analysis = self.document.analysis;
        let of_objects = analysis
            .object_methods
            .values()
            .flatten()
            .map(|record| &record.def);
        analysis
            .all_classes
            .values()
            .flat_map(Self::methods_of)
            .chain(of_objects)
            .filter(|method| is_in_this_document(method.body_span))
    }

    fn read_statements(&self) -> Vec<Statement> {
        let mut found: Vec<Statement> = Vec::new();
        for (class_q, class) in &self.document.analysis.all_classes {
            let Some(grammar) = self.document.grammar(class_q) else {
                continue;
            };
            let place = Place {
                grammar,
                class_q: Some(class_q),
                of_class: true,
                side: TclOoDefinitionSide::Class,
            };
            let statements = crate::references::class_definition_statements(
                self.document.source,
                self.document.dialect,
                self.document.analysis,
                class,
            );
            // The words of `oo::define $class method m {} {}` are read as a body
            // too.
            let spread: Vec<Span> = (statements.iter())
                .filter(|(_, at)| *at > 0)
                .map(|(command, _)| command.span)
                .collect();
            let is_repeated = |command: &SegmentedCommand| {
                let start = command.span.start();
                spread.iter().any(|whole| {
                    whole.start() < start && crate::member_sites::contains(*whole, start)
                })
            };
            for (command, at) in statements {
                if at == 0 && is_repeated(&command) {
                    continue;
                }
                self.add_definition(&command, at, place, &mut found);
            }
        }
        for command in self.document.commands() {
            let is_part_of_a_definition = found
                .iter()
                .filter(|statement| statement.definition.is_some())
                .any(|statement| {
                    statement.command.span == command.span
                        || command.argv.len() == 1
                            && statement
                                .command
                                .argv
                                .iter()
                                .any(|token| token.span == command.argv[0].span)
                });
            if is_part_of_a_definition {
                continue;
            }
            self.add_object_definition(&command, &mut found);
            found.push(Statement {
                command,
                definition: None,
                is_a_guess: false,
            });
        }
        for statement in &mut found {
            tell_a_dollar_from_braces(&mut statement.command);
        }
        found
    }

    /// The statements by which `command` defines one object.
    fn add_object_definition(&self, command: &SegmentedCommand, found: &mut Vec<Statement>) {
        let Some((grammar, statements)) =
            crate::member_sites::object_definition_statements(self.document, command)
        else {
            return;
        };
        let object = command
            .texts
            .get(1)
            .and_then(|object| self.receiver_named(object, command.span.start()));
        let place = Place {
            grammar,
            class_q: object.as_ref().map(|(class, _)| class.as_str()),
            of_class: object
                .as_ref()
                .is_some_and(|(_, bucket)| *bucket == MethodBucket::Class),
            side: TclOoDefinitionSide::Object,
        };
        for (statement, at) in &statements {
            self.add_definition(statement, *at, place, found);
        }
    }

    fn add_definition(
        &self,
        command: &SegmentedCommand,
        at: usize,
        place: Place<'_>,
        found: &mut Vec<Statement>,
    ) {
        let query = Some(self.document.dialect.surface_query());
        let member = command
            .texts
            .get(at)
            .and_then(|word| {
                place
                    .grammar
                    .tcloo_definition_member(word, place.side, query)
            })
            .or_else(|| {
                command
                    .texts
                    .get(at)
                    .and_then(|word| place.grammar.member(word))
            });
        if let Some(wrapper) = member.filter(|member| member.kind == MemberKind::Wrapper) {
            let inner = Place {
                side: place.side.wrapped_by(wrapper),
                ..place
            };
            let block = command
                .argv
                .get(at + 1)
                .filter(|token| command.argv.len() == at + 2 && token.kind == TokenType::Str);
            if let Some(block) = block {
                let region =
                    crate::references::strip_outer_braces(self.document.source, block.span);
                for (nested, at) in crate::references::definition_statements(
                    self.document.source,
                    self.document.dialect,
                    region,
                ) {
                    self.add_definition(&nested, at, inner, found);
                }
            } else if command.argv.len() > at + 1 {
                return self.add_definition(command, at + 1, inner, found);
            }
        }
        let on_class = place.of_class && place.side == TclOoDefinitionSide::Object
            || member.is_some_and(|member| {
                matches!(
                    member.effect,
                    MemberEffect::Callable {
                        receiver: MemberReceiver::TypeObject,
                        ..
                    }
                )
            });
        found.push(Statement {
            command: command.clone(),
            definition: Some(Definition {
                at,
                member,
                class_q: place.class_q.map(str::to_owned),
                side: if on_class {
                    MethodBucket::Class
                } else {
                    MethodBucket::Instance
                },
            }),
            is_a_guess: false,
        });
    }

    /// The statement whose own words hold `offset`, and the index of the word.
    pub(super) fn statement_at(&self, offset: u32) -> Option<(&Statement, usize)> {
        let statement = self
            .statements
            .iter()
            .filter(|statement| crate::member_sites::contains(statement.command.span, offset))
            .min_by_key(|statement| {
                let span = statement.command.span;
                (span.end() - span.start(), statement.definition.is_none())
            })?;
        let index = statement
            .command
            .argv
            .iter()
            .rposition(|token| token.span.start() <= offset)?;
        Some((statement, index))
    }
}

/// Where the definition statements that are read stand.
#[derive(Clone, Copy)]
struct Place<'a> {
    grammar: &'static DefinitionBodyGrammar,
    class_q: Option<&'a str>,
    /// The defined object is a class.
    of_class: bool,
    side: TclOoDefinitionSide,
}
