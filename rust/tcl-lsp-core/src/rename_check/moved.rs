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

use tcl_compiler::alias::moved_command;
use tcl_compiler::naming::{is_dynamic_word, normalise_qualified_name};
use tcl_lexer::Span;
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
    to: Name,
}

/// The names that commands and objects get in a program.
struct Bindings {
    classes: HashSet<Name>,
    made: Vec<Name>,
    moves: Vec<Move>,
}

impl Bindings {
    fn of(program: &Program<'_>) -> Self {
        let classes = program.hierarchy.classes.keys();
        let mut found = Self {
            classes: classes.map(|class| Name::Full(class.clone())).collect(),
            made: Vec::new(),
            moves: Vec::new(),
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
                    let mut classes = file.document.analysis.all_classes.iter();
                    let class = classes.find(|(_, class)| {
                        contains(command.span, class.name_span.start())
                            && key_tail(name) == class.name
                    });
                    let class = class.map(|(class, _)| Name::Full(class.clone()));
                    found
                        .made
                        .push(class.unwrap_or_else(|| Name::written(name)));
                }
                if let Some((from, to)) = moved_command(registry, command.name(), args) {
                    found.moves.push(Move {
                        file: index,
                        span: command.span,
                        from: Name::written(from),
                        to: Name::written(to),
                    });
                }
            }
        }
        for _ in &found.moves {
            for Move { from, to, .. } in &found.moves {
                if found.classes.iter().any(|class| class.may_be(from)) {
                    found.classes.insert(to.clone());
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
        let moved = self.moves.iter().map(|moved| &moved.to);
        !is_dynamic_word(name.tail())
            && self
                .made
                .iter()
                .chain(moved)
                .filter(|known| known.may_be(name))
                .count()
                > 1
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
        has_other
            && program.files.iter().enumerate().any(|(index, file)| {
                let analysis = file.document.analysis;
                file.statements.iter().any(|statement| {
                    let command = &statement.command;
                    let at = command.span.start();
                    let runs_again = index == moved.file
                        && at < moved.span.start()
                        && contains(command.span, moved.span.start());
                    let is_call = !command.name().starts_with("::")
                        && key_tail(command.name()) == tail
                        && (index != moved.file
                            || analysis.offset_is_inside_any_definition_body(at));
                    runs_again || is_call
                })
            })
    }
}

/// The first command that moves a class to a name that another one has, or can
/// have, at another time.
pub(super) fn find(program: &Program<'_>) -> Option<Finding> {
    if !matches!(program.target.kind, Kind::Method(_) | Kind::Property(_)) {
        return None;
    }
    let bindings = Bindings::of(program);
    let moved = bindings.moves.iter().find(|moved| {
        let Move { from, to, .. } = moved;
        let is_computed = is_dynamic_word(to.tail()) && !is_dynamic_word(from.tail());
        bindings.has_class(from)
            && (is_computed
                || bindings.has_class(to) && bindings.is_shared(to)
                || bindings.is_shared(from)
                || bindings.falls_back(program, moved, from)
                || bindings.falls_back(program, moved, to))
    })?;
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
