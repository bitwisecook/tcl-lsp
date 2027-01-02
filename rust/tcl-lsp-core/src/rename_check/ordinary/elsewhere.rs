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

//! Names in a script or a call that runs somewhere else: in a namespace that
//! only the running program knows, or behind the words of another command.

use std::collections::HashMap;

use super::commands::defines;
use super::{
    Cell, FRAME, VARIABLE_ROLES, cell_of, find_in_scopes, holder, level, overlap, scope_at,
    traits_of,
};
use crate::member_sites::contains;
use crate::rename_check::Finding;
use crate::rename_check::leftovers::{Place, RUN, Scan, Verdict, is_object_word};
use crate::rename_check::new_name::in_files;
use crate::rename_check::program::{Elsewhere, File, Kind, Program, Statement};
use tcl_compiler::analyser::{ScopeKind, is_unknown_namespace, runs_in_unknown_namespace};
use tcl_compiler::naming::is_dynamic_word;
use tcl_compiler::segmenter::SegmentedCommand;
use tcl_lexer::{Span, TokenType};
use tcl_registry::hooks::InlineCodegenHookId;
use tcl_registry::{ArgRole, BodyInterpreter, SubCommand, TclType, Traits};
use tcl_syntax::naming::{key_tail, qualify};

const OTHER_NAMESPACE: &str = "this script runs in a namespace that is only known when the \
                               program runs, and can use another command of this name";
const OTHER_INTERPRETER: &str =
    "this script runs in another interpreter, which has names of its own";
const UNCERTAIN: &str = "this path can also mean a name of another namespace";
const OWN: &str = "the namespace around this place has a variable of this name";

impl Scan<'_, '_> {
    /// Whether the analysis can't tell the namespace of the script at `offset`.
    pub(in crate::rename_check) fn is_in_an_unknown_namespace(&self, offset: u32) -> bool {
        runs_in_unknown_namespace(&self.file.document.analysis.global_scope, offset)
            || is_unknown_namespace(&self.namespace_at(offset))
            || self.is_in_a_child(offset)
            || self.enters_a_namespace_after(0, offset)
    }

    /// Whether a word behind `start` runs the script at `offset` in a namespace
    /// that the analysis doesn't see.
    pub(super) fn enters_a_namespace_after(&self, start: u32, offset: u32) -> bool {
        let mut words = self.elsewhere().namespaces.iter();
        words.any(|word| word.start() >= start && contains(*word, offset))
    }

    fn elsewhere(&self) -> &Elsewhere {
        self.file.elsewhere.get_or_init(|| {
            let mut found = Elsewhere {
                namespaces: Vec::new(),
                children: Vec::new(),
            };
            for statement in &self.file.statements {
                self.add_unseen_namespaces(statement, &mut found.namespaces);
                if let Some(call) = self.passed_call(statement) {
                    self.add_unseen_namespaces(&call.statement, &mut found.namespaces);
                }
                let words = statement.command.argv.iter().enumerate().skip(1);
                let scripts = words.filter(|(index, _)| self.runs_in_a_child(statement, *index));
                found.children.extend(scripts.map(|(_, word)| word.span));
            }
            found
        })
    }

    /// Adds the scripts of a `namespace inscope`, or of a `namespace eval` whose
    /// script is no single word.
    fn add_unseen_namespaces(&self, statement: &Statement, found: &mut Vec<Span>) {
        let argv = &statement.command.argv;
        if statement.definition.is_some() {
            return;
        }
        let is_name = |index: &usize| self.has_role(statement, *index, &[ArgRole::NamespaceName]);
        let Some(name) = (1..argv.len()).find(is_name) else {
            return;
        };
        let analysis = self.file.document.analysis;
        let start = statement.command.span.start();
        for (index, word) in argv.iter().enumerate().skip(name + 1) {
            if !matches!(word.kind, TokenType::Str | TokenType::Esc) || !self.runs(statement, index)
            {
                continue;
            }
            let in_scope = find_in_scopes(&analysis.global_scope, 0, &mut |scope| {
                let body = scope.body_span?;
                (scope.kind == ScopeKind::Namespace
                    && body.start() >= start
                    && overlap(body, word.span))
                .then_some(())
            });
            let mut overrides = analysis.namespace_overrides.iter();
            if in_scope.is_none() && !overrides.any(|(body, _)| overlap(*body, word.span)) {
                found.push(word.span);
            }
        }
    }

    /// Whether `path` can find the renamed name, because its namespace is
    /// unknown.
    pub(super) fn finds_elsewhere(&self, offset: u32, path: &str) -> bool {
        !path.starts_with("::")
            && key_tail(path) == self.program.target.name
            && self.is_in_an_unknown_namespace(offset)
    }

    /// Whether the text at the place can run in a namespace that isn't seen
    /// there: `apply [list {} {work 1} app]`.
    pub(super) fn is_a_text_for_elsewhere(&self, place: &Place<'_>) -> bool {
        let runs = |scan: &Scan<'_, '_>, statement: &Statement| {
            let argv = &statement.command.argv;
            (1..argv.len())
                .filter(|index| {
                    argv[*index].kind != TokenType::Str
                        && is_dynamic_word(Self::word(statement, *index))
                })
                .any(|index| {
                    scan.has_role(statement, index, &[ArgRole::LambdaLiteral])
                        || scan.runs(statement, index)
                            && (1..index).any(|name| {
                                scan.has_role(statement, name, &[ArgRole::NamespaceName])
                            })
                })
        };
        let runs_a_value = || {
            self.program.files.iter().any(|file| {
                let scan = Scan {
                    program: self.program,
                    file,
                };
                file.statements.iter().any(|statement| {
                    runs(&scan, statement)
                        || scan
                            .passed_call(statement)
                            .is_some_and(|call| runs(&scan, &call.statement))
                })
            })
        };
        !self.path_of(place).1.starts_with("::")
            && !self.is_replaced_by_its_value(place)
            && matches!(self.text_verdict(place), Verdict::Text)
            && *self
                .program
                .answers
                .runs_a_value_elsewhere
                .get_or_init(runs_a_value)
    }

    /// The call that the words of the statement belong to: `work 1` of
    /// `coroutine name work 1`, and the target of an alias.
    pub(in crate::rename_check) fn passed_call(&self, statement: &Statement) -> Option<PassedCall> {
        if statement.definition.is_some() {
            return None;
        }
        let args = super::arguments(statement);
        let command = &statement.command;
        let registry = self.file.document.registry;
        let of_a_prefix = registry
            .command_prefixes(command.name(), &args)
            .into_iter()
            .map(|(argument, _)| argument + 1)
            .max()
            .filter(|index| !Self::word(statement, index - 1).starts_with('-'));
        let of_a_child = || {
            let operation = self.operation_of_a_child(statement)?;
            operation.command_prefix_resolver.map(|_| 3)
        };
        let from = of_a_prefix
            .or_else(of_a_child)
            .or_else(|| self.joined_script(statement));
        let Some(from) = from else {
            return self.call_of_an_alias(statement);
        };
        (from < command.argv.len()).then(|| PassedCall {
            from,
            before: 0,
            statement: call_from(statement, from),
        })
    }

    /// The first of several words that the statement joins to one script:
    /// `after 0 work 1`.
    pub(in crate::rename_check) fn joined_script(&self, statement: &Statement) -> Option<usize> {
        let args = super::arguments(statement);
        let registry = self.file.document.registry;
        let head = statement.command.name();
        let joins = Traits::SCRIPT_CONCATENATES_ARGS | Traits::DEFERS_BODY;
        if args.len() < 2 || !traits_of(self.file, statement).intersects(joins) {
            return None;
        }
        // Behind the level of an `uplevel`.
        let first = usize::from(level(statement).is_some());
        (first..args.len() - 1)
            .find(|argument| {
                let alone = registry.arg_indices_for_role(head, &args[..=*argument], ArgRole::Body);
                alone.contains(argument)
            })
            .map(|argument| argument + 1)
    }

    fn call_of_an_alias(&self, statement: &Statement) -> Option<PassedCall> {
        let command = &statement.command;
        let files = &self.program.files;
        let aliases = self.program.answers.aliases.get_or_init(|| {
            let all = files
                .iter()
                .map(|file| &file.document.analysis.command_aliases);
            let names = all.flat_map(HashMap::keys);
            names.map(|name| key_tail(name).to_owned()).collect()
        });
        if !aliases.contains(key_tail(command.name())) {
            return None;
        }
        let mut files = files.iter();
        let alias = files.find_map(|file| {
            let aliases = &file.document.analysis.command_aliases;
            let start = command.span.start();
            let name = self
                .file
                .command_named(command.name(), start, |name| aliases.contains_key(name))?;
            aliases.get(&name)
        })?;
        let before = alias.extras.len() + 1;
        let mut call = command.clone();
        let head = *call.argv.first()?;
        call.argv.splice(..1, vec![head; before]);
        let words = std::iter::once(&alias.target).chain(&alias.extras);
        call.texts.splice(..1, words.cloned());
        if let Some(flags) = &mut call.expand_word {
            flags.splice(..1, vec![false; before]);
        }
        Some(PassedCall {
            from: 1,
            before,
            statement: Statement {
                command: call,
                definition: None,
                is_a_guess: false,
            },
        })
    }

    /// What `child eval …` or `child alias …` does, for an interpreter `child`
    /// that the program creates.
    fn operation_of_a_child(&self, statement: &Statement) -> Option<&'static SubCommand> {
        let command = &statement.command;
        let (head, operation) = (command.name(), Self::word(statement, 1));
        let registry = self.file.document.registry;
        let is_unknown = is_object_word(command.argv.first()?.kind)
            || registry.get(head).is_none()
                && self.called_procedure(head, command.span.start()).is_none();
        if !is_unknown || operation.is_empty() || self.receiver(statement).is_some() {
            return None;
        }
        let makers = self.program.answers.makers.get_or_init(|| {
            let mut found: Vec<String> = Vec::new();
            let statements = self.program.files.iter().flat_map(|file| &file.statements);
            for statement in statements {
                let name = statement.command.name();
                let makes = registry
                    .get(name)
                    .and_then(|spec| spec.resolve_subcommand(Self::word(statement, 1)))
                    .is_some_and(|sub| sub.defines_command_at.is_some());
                if makes && !found.iter().any(|known| known == name) {
                    found.push(name.to_owned());
                }
            }
            found
        });
        makers
            .iter()
            .find_map(|name| registry.get(name)?.resolve_subcommand(operation))
    }

    /// Whether the word at `index` is a script for another interpreter.
    pub(in crate::rename_check) fn runs_in_a_child(
        &self,
        statement: &Statement,
        index: usize,
    ) -> bool {
        let selects = |operation: &SubCommand| match operation.body_interpreter {
            BodyInterpreter::Argument(path) => Some(usize::from(path) + 1),
            BodyInterpreter::Current => None,
        };
        let registry = self.file.document.registry;
        let spec = registry.get(statement.command.name());
        let own = spec
            .and_then(|spec| spec.resolve_subcommand(Self::word(statement, 1)))
            .and_then(selects);
        match own {
            Some(path) => index > path && !Self::word(statement, path).is_empty(),
            None => {
                index > 1
                    && self
                        .operation_of_a_child(statement)
                        .and_then(selects)
                        .is_some()
            }
        }
    }

    /// Whether `offset` stands in a script for another interpreter.
    pub(super) fn is_in_a_child(&self, offset: u32) -> bool {
        let mut scripts = self.elsewhere().children.iter();
        scripts.any(|script| contains(*script, offset))
    }

    /// The verdict on a word of a call that the statement passes on.
    pub(in crate::rename_check) fn passed_verdict(&self, place: &Place<'_>) -> Option<Verdict> {
        let call = self.passed_call(place.statement)?;
        let index = place.index.checked_sub(call.from)? + call.before;
        let passed = Place {
            span: place.span,
            statement: &call.statement,
            index,
            whole: place.whole,
        };
        let runs_there = |start: u32| {
            self.has_role(&call.statement, index, &[ArgRole::Expr])
                && self.can_start_a_command(start)
        };
        if let Kind::Procedure(command) = &self.program.target.kind {
            // An alias finds its command from the global namespace.
            let (start, path) = self.path_of(place);
            let is_target = index == 0
                && self.operation_of_a_child(place.statement).is_some()
                && qualify("::", path) == *command;
            let names_it =
                || self.finds_elsewhere(start, path) || self.names_command(command, path, start);
            if is_target || runs_there(start) && names_it() {
                return Some(Verdict::Used(RUN));
            }
        }
        if !matches!(self.program.target.kind, Kind::Cell(_)) {
            return Some(if call.before == 0 {
                self.verdict(&passed)
            } else {
                self.verdict_here(&passed)
            });
        }
        // The call can run in another frame than the statement.
        let names_it = index > 0
            && self.is_element(&passed)
            && (self.asks_for(&call.statement, index)
                || self.has_role(&call.statement, index, &VARIABLE_ROLES)
                || self.has_role(&call.statement, index, &[ArgRole::Expr])
                || self.runs(&call.statement, index));
        names_it.then_some(Verdict::Used(FRAME))
    }

    /// The word of the statement that names the parameter's procedure, if the
    /// statement asks for its parameters: `info args name`.
    fn asks_for_parameters(&self, cell: &Cell, statement: &Statement) -> Option<usize> {
        let Cell::Local { body, .. } = cell else {
            return None;
        };
        let introspects = Traits::INTROSPECTS_BY_NAME | Traits::REFLECTS_COMMAND_NAMES;
        if !traits_of(self.file, statement).contains(introspects) {
            return None;
        }
        let index = (1..statement.command.argv.len())
            .find(|index| self.has_role(statement, *index, &[ArgRole::CommandName]))?;
        if !self.is_a_parameter(cell) {
            return None;
        }
        let procedure = Self::word(statement, index);
        let found = self.called_procedure(procedure, statement.command.span.start());
        let is_ours = found.is_none_or(|name| {
            let mut files = self.program.files.iter();
            files.any(|file| {
                let mut definitions = file.document.analysis.proc_declarations(&name);
                definitions.any(|procedure| overlap(procedure.body_span, *body))
            })
        });
        is_ours.then_some(index)
    }

    /// Whether the word at `index` names a parameter of the procedure that the
    /// word before it names, as in `info default name parameter value`.
    pub(super) fn names_the_parameter(
        &self,
        cell: &Cell,
        statement: &Statement,
        index: usize,
    ) -> bool {
        let is_behind = |statement: &Statement, index: usize| {
            self.asks_for_parameters(cell, statement)
                .is_some_and(|procedure| index == procedure + 1)
        };
        is_behind(statement, index)
            || self.listed_call(statement).is_some_and(|call| {
                index
                    .checked_sub(1)
                    .is_some_and(|index| is_behind(&call, index))
            })
    }

    fn asks_for(&self, statement: &Statement, index: usize) -> bool {
        matches!(&self.program.target.kind, Kind::Cell(cell)
            if self.names_the_parameter(cell, statement, index))
    }

    /// The call that `list` makes of its words.
    fn listed_call(&self, statement: &Statement) -> Option<Statement> {
        let spec = self.file.document.registry.get(statement.command.name())?;
        (spec.inline_codegen_hook == Some(InlineCodegenHookId::List)
            && statement.command.argv.len() > 1)
            .then(|| call_from(statement, 1))
    }

    fn is_a_parameter(&self, cell: &Cell) -> bool {
        let Cell::Local { uri, body } = cell else {
            return false;
        };
        let name = &self.program.target.name;
        let mut files = self.program.files.iter().filter(|file| file.uri == uri);
        files.any(|file| {
            file.procedures().any(|procedure| {
                procedure.body_span == *body
                    && procedure.params.iter().any(|param| param.name == *name)
            })
        })
    }

    /// Whether the statement lists the parameters of the procedure.
    pub(super) fn lists_the_parameters(&self, cell: &Cell, statement: &Statement) -> bool {
        self.asks_for_parameters(cell, statement).is_some()
            && self
                .file
                .document
                .registry
                .get(statement.command.name())
                .and_then(|spec| spec.return_type_for_call(&super::arguments(statement)))
                == Some(TclType::List)
    }

    /// The verdict on a place where the variable itself is not in reach.
    pub(super) fn verdict_on_a_parameter(&self, cell: &Cell, place: &Place<'_>) -> Verdict {
        if !self.is_a_parameter(cell) {
            return Verdict::Harmless;
        }
        let asks_for_it = || {
            self.program.files.iter().any(|file| {
                let scan = Scan {
                    program: self.program,
                    file,
                };
                let asks =
                    |statement: &Statement| scan.asks_for_parameters(cell, statement).is_some();
                file.statements.iter().any(|statement| {
                    asks(statement)
                        || scan.listed_call(statement).is_some_and(|call| asks(&call))
                        || scan
                            .passed_call(statement)
                            .is_some_and(|call| asks(&call.statement))
                })
            })
        };
        match self.text_verdict(place) {
            Verdict::Text
                if *self
                    .program
                    .answers
                    .asks_for_the_parameter
                    .get_or_init(asks_for_it) =>
            {
                Verdict::Text
            }
            _ => Verdict::Harmless,
        }
    }
}

/// The call that the words of `statement` make from the one at `from` on.
fn call_from(statement: &Statement, from: usize) -> Statement {
    let command = &statement.command;
    let expand_word = command.expand_word.as_ref();
    Statement {
        command: SegmentedCommand {
            argv: command.argv[from..].to_vec(),
            texts: command.texts[from..].to_vec(),
            expand_word: expand_word.map(|flags| flags[from..].to_vec()),
            ..command.clone()
        },
        definition: None,
        is_a_guess: false,
    }
}

/// A call whose last words are the words of a statement, from `from` on.
pub(in crate::rename_check) struct PassedCall {
    pub(in crate::rename_check) from: usize,
    /// How many words of the call the statement does not write.
    pub(in crate::rename_check) before: usize,
    pub(in crate::rename_check) statement: Statement,
}

/// A name that the rename changes in a script for another interpreter and also
/// elsewhere.
pub(in crate::rename_check) fn edits_in_another_interpreter(
    program: &Program<'_>,
) -> Option<Finding> {
    if !matches!(
        program.target.kind,
        Kind::Procedure(_) | Kind::Namespace(_) | Kind::Cell(Cell::Shared(_))
    ) {
        return None;
    }
    let is_elsewhere = program.files.iter().any(|file| {
        let scan = Scan { program, file };
        let mut edits = file.edits.iter();
        edits.any(|edit| !scan.is_in_a_child(edit.start()))
    });
    if !is_elsewhere {
        return None;
    }
    in_files(program, |file| {
        let scan = Scan { program, file };
        let mut edits = file.edits.iter().copied();
        edits.find(|edit| scan.is_in_a_child(edit.start()))
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: OTHER_INTERPRETER.to_owned(),
    })
}

/// An edited command in a script whose namespace is unknown, where the program
/// has another command of the same name.
pub(in crate::rename_check) fn edits_in_an_unknown_namespace(
    program: &Program<'_>,
) -> Option<Finding> {
    let (Kind::Procedure(name) | Kind::Namespace(name)) = &program.target.kind else {
        return None;
    };
    let is_another = |other: &String| other != name && key_tail(other) == program.target.name;
    let has_another = program.files.iter().any(|file| {
        let analysis = file.document.analysis;
        analysis.all_procs.keys().any(is_another)
    });
    if !has_another {
        return None;
    }
    in_files(program, |file| {
        let scan = Scan { program, file };
        let source = file.document.source;
        file.edits.iter().copied().find(|edit| {
            let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | ':');
            let before = source[..edit.start() as usize].trim_end_matches(is_part);
            !source[before.len()..].starts_with("::")
                && !is_dynamic_word(file.text(*edit))
                && scan.is_in_an_unknown_namespace(edit.start())
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: OTHER_NAMESPACE.to_owned(),
    })
}

/// An edited name of a global variable in the script of a namespace that has a
/// variable of that name itself.
pub(in crate::rename_check) fn edits_a_name_of_its_own(program: &Program<'_>) -> Option<Finding> {
    let Kind::Cell(Cell::Shared(cell)) = &program.target.kind else {
        return None;
    };
    if holder(cell) != "::" {
        return None;
    }
    in_files(program, |file| {
        let global = &file.document.analysis.global_scope;
        let scan = Scan { program, file };
        file.edits.iter().copied().find(|edit| {
            let source = file.document.source;
            if source[..edit.start() as usize].ends_with("::")
                || scope_at(global, edit.start(), 0).kind != ScopeKind::Namespace
            {
                return false;
            }
            let own = qualify(&scan.namespace_at(edit.start()), &program.target.name);
            own != *cell && program.files.iter().any(|file| holds(file, &own))
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: OWN.to_owned(),
    })
}

/// An edited relative path as `a::name` in a namespace `b`, which can mean
/// `::b::a::name` or `::a::name`, where the program has the other one.
pub(in crate::rename_check) fn edits_an_uncertain_path(program: &Program<'_>) -> Option<Finding> {
    let is_ours = |name: &str| match &program.target.kind {
        Kind::Namespace(namespace) => name
            .strip_prefix(namespace.as_str())
            .is_some_and(|rest| rest.starts_with("::")),
        Kind::Cell(Cell::Shared(cell)) => name == cell,
        _ => false,
    };
    if !matches!(
        program.target.kind,
        Kind::Namespace(_) | Kind::Cell(Cell::Shared(_))
    ) {
        return None;
    }
    in_files(program, |file| {
        let scan = Scan { program, file };
        let looks_outside = file.document.analysis.ns_var_global_fallback();
        file.edits.iter().copied().find(|edit| {
            let path = path_around(file.document.source, *edit);
            let here = scan.namespace_at(edit.start());
            if path.starts_with("::") || !path.contains("::") || here == "::" {
                return false;
            }
            let (own, outer) = (qualify(&here, path), qualify("::", path));
            let command = file.command_named(path, edit.start(), |name| defines(program, name));
            let holds_it = |cell: &str| program.files.iter().any(|file| holds_unedited(file, cell));
            command.is_some_and(|name| !is_ours(&name))
                || !is_ours(&own) && holds_it(&own)
                || looks_outside && !is_ours(&outer) && holds_it(&outer)
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: UNCERTAIN.to_owned(),
    })
}

/// The whole path that an edit is a part of.
fn path_around(source: &str, edit: Span) -> &str {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | ':');
    let start = source[..edit.start() as usize]
        .trim_end_matches(is_part)
        .len();
    let rest = &source[edit.end() as usize..];
    let end = source.len() - rest.trim_start_matches(is_part).len();
    source[start..end].trim_start_matches(['$', '{'])
}

/// Whether the file has a place that names or makes the variable `cell` and
/// that the rename leaves as it is.
fn holds_unedited(file: &File<'_>, cell: &str) -> bool {
    let mut words = file.document.analysis.qualified_var_refs.iter();
    words.any(|word| word.qualified_name == cell && !file.is_edited(word.span)) || makes(file, cell)
}

/// Whether the file has a place that names or makes the variable `cell`.
fn holds(file: &File<'_>, cell: &str) -> bool {
    let analysis = file.document.analysis;
    let mut words = analysis.qualified_var_refs.iter();
    words.any(|word| word.qualified_name == cell) || makes(file, cell)
}

fn makes(file: &File<'_>, cell: &str) -> bool {
    find_in_scopes(&file.document.analysis.global_scope, 0, &mut |scope| {
        let variable = scope.variables.get(key_tail(cell));
        let links = scope
            .variables
            .values()
            .any(|variable| variable.link_target.as_deref() == Some(cell));
        let declares = variable.is_some_and(|variable| {
            scope.kind == ScopeKind::Namespace
                && !file.is_edited(variable.definition_span)
                && cell_of(file, scope, key_tail(cell)) == cell
        });
        (links || declares).then_some(())
    })
    .is_some()
}
