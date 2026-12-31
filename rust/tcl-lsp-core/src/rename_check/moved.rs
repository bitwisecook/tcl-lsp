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

use tcl_compiler::alias::command_table_transitions;
use tcl_compiler::naming::is_dynamic_word;
use tcl_registry::CommandBindingTransition;
use tcl_syntax::naming::key_tail;

use super::Finding;
use super::program::{Kind, Program};
use crate::member_sites::object_definition_statements;

/// Why a class name that goes to another class stops a rename.
const MOVED: &str = "this gives a class a name that another class has at another time, so a call \
                     can reach either of them";

/// The first command that moves a class to a name that another one has, or can
/// have, at another time.
pub(super) fn find(program: &Program<'_>) -> Option<Finding> {
    if !matches!(program.target.kind, Kind::Method(_) | Kind::Property(_)) {
        return None;
    }
    let mut classes: HashSet<String> = program
        .hierarchy
        .classes
        .keys()
        .map(|class| key_tail(class).to_owned())
        .collect();
    let (mut made, mut moves) = (Vec::new(), Vec::new());
    for (index, file) in program.files.iter().enumerate() {
        let registry = file.document.registry;
        for statement in &file.statements {
            let command = &statement.command;
            let args = command.texts.get(1..).unwrap_or_default();
            let named = args
                .first()
                .and_then(|method| registry.uniform_manufacturer_names_instance_at(method));
            made.extend(named.and_then(|at| args.get(at)).map(|name| key_tail(name)));
            let transitions = command_table_transitions(registry, command.name(), args);
            let bindings = transitions.command_bindings();
            if bindings.into_iter().any(|binding| {
                matches!(
                    binding,
                    CommandBindingTransition::Move { .. }
                        | CommandBindingTransition::Unknown { .. }
                )
            }) && let [from, to, ..] = args
            {
                moves.push((index, command.span, from, key_tail(to)));
            }
        }
    }
    for _ in &moves {
        for (.., from, to) in &moves {
            if classes.contains(key_tail(from)) {
                classes.insert((*to).to_owned());
            }
        }
    }
    let names = |name: &str| {
        let made = made.iter().filter(|known| **known == name).count();
        made + moves.iter().filter(|(.., to)| *to == name).count()
    };
    let of_class = |name: &str| classes.contains(key_tail(name)) || is_dynamic_word(name);
    moves
        .iter()
        .filter(|(.., from, _)| of_class(from))
        .find(|(.., from, to)| {
            let is_computed = is_dynamic_word(to) && !is_dynamic_word(from);
            is_computed || of_class(to) && names(to) > 1 || names(key_tail(from)) > 1
        })
        .map(|(file, span, ..)| Finding {
            file: *file,
            span: Some(*span),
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
