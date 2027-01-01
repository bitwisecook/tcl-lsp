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
//! Classes and objects that don't stay what their definition says: a class
//! name that goes from one class to another, and an object that gets another
//! class.

use std::collections::HashSet;

use tcl_compiler::alias::{
    command_table_transitions, frees_command_name, is_current_interpreter, moved_command,
    subject_word,
};
use tcl_compiler::naming::{is_dynamic_word, normalise_qualified_name};
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
use tcl_registry::state_transition::CommandBindingTransition;
use tcl_syntax::naming::key_tail;

use super::Finding;
use super::program::{Kind, Program};
use crate::member_sites::{contains, object_definition_statements};

/// Why a class name that goes to another class stops a rename.
const MOVED: &str = "this gives a class a name that another class has at another time, so a call \
                     can reach either of them";

/// A command name as far as its namespace is known.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Name {
    Full(String),
    /// The last part of a name that can be in several namespaces.
    Tail(String),
}

impl Name {
    fn written(word: &str) -> Self {
        if word.starts_with("::") {
            Self::Full(normalise_qualified_name(word))
        } else {
            Self::Tail(key_tail(word).to_owned())
        }
    }

    fn tail(&self) -> &str {
        match self {
            Self::Full(name) => key_tail(name),
            Self::Tail(name) => name,
        }
    }

    fn may_be(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Full(a), Self::Full(b)) => a == b,
            _ => self.tail() == other.tail(),
        }
    }
}

struct Move {
    file: usize,
    span: Span,
    from: Name,
    /// `None` when the command is deleted.
    to: Option<Name>,
}

/// The names that commands and objects get in a program.
struct Bindings {
    classes: HashSet<Name>,
    made: Vec<Name>,
    moves: Vec<Move>,
    /// From the command to its alias.
    aliases: Vec<Move>,
}

impl Bindings {
    fn of(program: &Program<'_>) -> Self {
        let classes = program.hierarchy.classes.keys();
        let mut found = Self {
            classes: classes.map(|class| Name::Full(class.clone())).collect(),
            made: Vec::new(),
            moves: Vec::new(),
            aliases: Vec::new(),
        };
        for (index, file) in program.files.iter().enumerate() {
            let registry = file.document.registry;
            for statement in &file.statements {
                let command = &statement.command;
                let args = command.texts.get(1..).unwrap_or_default();
                let named = args
                    .first()
                    .and_then(|method| registry.uniform_manufacturer_names_instance_at(method));
                if let Some(name) = named.and_then(|at| args.get(at)) {
                    // drift-ok: the span says which class the command makes.
                    let classes = file.document.analysis.all_classes.iter();
                    let class = classes
                        .filter(|(_, class)| {
                            contains(command.span, class.name_span.start())
                                && key_tail(name) == class.name
                        })
                        .min_by_key(|(_, class)| class.name_span.start());
                    let class = class.map(|(class, _)| Name::Full(class.clone()));
                    found
                        .made
                        .push(class.unwrap_or_else(|| Name::written(name)));
                }
                let aliases = aliases_made(registry, command.name(), args).into_iter();
                found.aliases.extend(aliases.map(|(alias, target)| Move {
                    file: index,
                    span: command.span,
                    from: Name::written(&target),
                    to: Some(Name::written(&alias)),
                }));
                if let Some((from, to)) = freed_name(registry, command.name(), args) {
                    found.moves.push(Move {
                        file: index,
                        span: command.span,
                        from: Name::written(from),
                        to: to.map(Name::written),
                    });
                }
            }
        }
        for _ in &found.moves {
            for Move { from, to, .. } in &found.moves {
                if found.classes.iter().any(|class| class.may_be(from)) {
                    found.classes.extend(to.clone());
                }
            }
        }
        found
    }

    fn has_class(&self, name: &Name) -> bool {
        is_dynamic_word(name.tail()) || self.classes.iter().any(|class| class.may_be(name))
    }

    /// Whether the name is given more than once.
    fn is_shared(&self, name: &Name) -> bool {
        let moved = self.moves.iter().filter_map(|moved| moved.to.as_ref());
        !is_dynamic_word(name.tail())
            && self
                .made
                .iter()
                .chain(moved)
                .filter(|known| known.may_be(name))
                .count()
                > 1
    }

    /// The first alias of a class whose name is also the one of another command.
    fn shared_alias(&self) -> Option<&Move> {
        self.aliases.iter().find(|alias| {
            let Some(name) = &alias.to else {
                return false;
            };
            let moved = self.moves.iter().filter_map(|moved| moved.to.as_ref());
            let is_same = |other: &Move| other.to.as_ref().is_some_and(|other| other.may_be(name));
            self.has_class(&alias.from)
                && (self
                    .made
                    .iter()
                    .chain(moved)
                    .any(|known| known.may_be(name))
                    || (self.aliases.iter())
                        .any(|other| is_same(other) && !other.from.may_be(&alias.from)))
        })
    }

    /// Whether a call by the last part of `name` can reach a class of another
    /// namespace before or after `moved`.
    fn falls_back(&self, program: &Program<'_>, moved: &Move, name: &Name) -> bool {
        let tail = name.tail();
        let same_tail = self.classes.iter().filter(|class| class.tail() == tail);
        let has_other = match name {
            Name::Full(_) => same_tail.filter(|class| *class != name).count() > 0,
            Name::Tail(_) => same_tail.filter(|class| *class != name).count() > 1,
        };
        // A later call never reaches the class that went away.
        let changes_only_this = *name == moved.from
            && (program.target.classes().iter()).all(|class| Name::Full(class.clone()) == *name);
        has_other
            && program.files.iter().enumerate().any(|(index, file)| {
                let analysis = file.document.analysis;
                file.statements.iter().any(|statement| {
                    let command = &statement.command;
                    let at = command.span.start();
                    let is_later = index != moved.file
                        || !changes_only_this && at > moved.span.start()
                        || analysis.offset_is_inside_any_definition_body(at);
                    let runs_again = index == moved.file
                        && at < moved.span.start()
                        && contains(command.span, moved.span.start());
                    let is_call = is_later && command.texts.iter().any(|text| names(text, tail));
                    runs_again || is_call
                })
            })
    }
}

/// The name that `head args…` can take from its command, and the new one.
fn freed_name<'a>(
    registry: &CommandRegistry,
    head: &'a str,
    args: &'a [String],
) -> Option<(&'a str, Option<&'a str>)> {
    let first = args.first()?;
    if let Some((from, to)) = moved_command(registry, head, args) {
        return Some((from, Some(to)));
    }
    if frees_command_name(registry, head, args) {
        return Some((first, None));
    }
    registry
        .is_destructive_object_method(first)
        .then_some((head, None))
}

/// The literal name of each alias that `head args…` makes in this interpreter,
/// and the command that it stands for.
fn aliases_made(registry: &CommandRegistry, head: &str, args: &[String]) -> Vec<(String, String)> {
    command_table_transitions(registry, head, args)
        .command_bindings()
        .filter_map(|binding| match binding {
            CommandBindingTransition::Alias {
                source_interpreter,
                alias,
                target_interpreter,
                target,
                ..
            } if is_current_interpreter(source_interpreter)
                && is_current_interpreter(target_interpreter) =>
            {
                Some((
                    alias.literal()?.to_owned(),
                    subject_word(target, args)?.to_owned(),
                ))
            }
            _ => None,
        })
        .collect()
}

/// Whether `text` has a word with the last part `tail` that isn't absolute.
fn names(text: &str, tail: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || "[]{}\";".contains(c))
        .any(|word| !word.starts_with("::") && key_tail(word) == tail)
}

/// The first command that moves a class to a name that another one has, or can
/// have, at another time.
pub(super) fn find(program: &Program<'_>) -> Option<Finding> {
    if !matches!(program.target.kind, Kind::Method(_) | Kind::Property(_)) {
        return None;
    }
    let bindings = Bindings::of(program);
    let moved = bindings.moves.iter().find(|moved| {
        let from = &moved.from;
        let is_taken = |to: &Name| {
            is_dynamic_word(to.tail()) && !is_dynamic_word(from.tail())
                || bindings.has_class(to) && bindings.is_shared(to)
                || bindings.falls_back(program, moved, to)
        };
        bindings.has_class(from)
            && (moved.to.as_ref().is_some_and(is_taken)
                || moved.to.is_some() && bindings.is_shared(from)
                || bindings.falls_back(program, moved, from))
    });
    let moved = moved.or_else(|| bindings.shared_alias())?;
    Some(Finding {
        file: moved.file,
        span: Some(moved.span),
        reason: MOVED.to_owned(),
    })
}

/// Whether some object of the program gets another class or a mixin.
pub(super) fn changes_an_object(program: &Program<'_>) -> bool {
    program.files.iter().any(|file| {
        file.statements.iter().any(|statement| {
            let command = &statement.command;
            let defined = object_definition_statements(file.document, command);
            defined.is_some_and(|(_, statements)| {
                statements.iter().any(|(statement, at)| {
                    let word = statement.texts.get(at + 1);
                    word.is_some_and(|word| {
                        is_dynamic_word(word)
                            || (file.document)
                                .receiver(word, command.span.start())
                                .is_some()
                    })
                })
            })
        })
    })
}
