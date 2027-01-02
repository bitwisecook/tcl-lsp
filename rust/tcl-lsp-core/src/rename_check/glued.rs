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

//! A program can ask for names, as `info vars t*` and `self method` do, and
//! write another text directly before or behind one: `"$name$suffix"`. What
//! that makes changes with the rename, and no text shows the old name there.

use tcl_compiler::naming::is_dynamic_word;
use tcl_compiler::segmenter::WordFragment;
use tcl_lexer::TokenType;
use tcl_registry::Traits;
use tcl_syntax::glob::string_match;
use tcl_syntax::naming::key_tail;

use super::Finding;
use super::flow::{LazyFlow, Node, variables_in};
use super::indirect::lists_the_variable;
use super::leftovers::Scan;
use super::measured::gives_renamed_name;
use super::ordinary::{Cell, traits_of};
use super::program::{Kind, Program, Statement};
use crate::member_sites::contains;

const GLUED: &str =
    "the program joins the name, which the language gives it, with another text here";

/// The first word that joins the renamed name with another text.
pub(super) fn find(flow: &LazyFlow<'_, '_>, new_name: &str) -> Option<Finding> {
    let program = flow.program;
    let gives_it = |scan: &Scan<'_, '_>, statement: &Statement| match &program.target.kind {
        Kind::Method(_) => scan.tells_a_name(statement),
        _ => lists_the_name(scan, statement),
    };
    let mut scans = program.files.iter().map(|file| Scan { program, file });
    if !scans.any(|scan| program.statements(scan.file).any(|at| gives_it(&scan, at))) {
        return None;
    }
    let flow = flow.get();
    let start = flow.asked.iter().filter(|(file, index, _)| {
        let scan = Scan {
            program,
            file: &program.files[*file],
        };
        gives_it(&scan, &scan.file.statements[*index])
            && (!matches!(program.target.kind, Kind::Method(_))
                || gives_renamed_name(flow, (*file, *index), new_name) == Some(true))
    });
    let reached = flow.reached(start.map(|(.., node)| node.clone()));
    let places = reached.iter().filter_map(|node| match node {
        Node::Word(file, index, word) => Some((*file, *index, *word)),
        _ => None,
    });
    let is_joined = |&(file, index, word): &(usize, usize, usize)| {
        let command = &program.files[file].statements[index].command;
        let fragments = command.word_fragments.get(word);
        fragments.is_some_and(|fragments| {
            let scope = flow.scope_at(file, command.span.start());
            (0..fragments.len()).any(|at| {
                let holds_it = match fragments[at].token.kind {
                    TokenType::Esc | TokenType::Str => false,
                    TokenType::Var => variables_in(&fragments[at].text)
                        .iter()
                        .any(|name| reached.contains(&flow.variable(scope, name))),
                    _ => true,
                };
                holds_it && is_glued(fragments, at)
            })
        })
    };
    let (file, index, word) = places.filter(is_joined).min()?;
    Some(Finding {
        file,
        span: Some(program.files[file].statements[index].command.argv[word].span),
        reason: GLUED.to_owned(),
    })
}

/// Whether another text or value stands directly beside the fragment `at`.
fn is_glued(fragments: &[WordFragment], at: usize) -> bool {
    let joins = |other: &WordFragment, last: bool| {
        let text = &other.text;
        let c = if last {
            text.chars().next_back()
        } else {
            text.chars().next()
        };
        other.token.kind != TokenType::Esc || c.is_some_and(|c| c.is_alphanumeric() || c == '_')
    };
    at > 0 && joins(&fragments[at - 1], true)
        || fragments
            .get(at + 1)
            .is_some_and(|other| joins(other, false))
}

/// Whether the command lists names, and the renamed one can be among them.
pub(super) fn lists_the_name(scan: &Scan<'_, '_>, statement: &Statement) -> bool {
    let target = &scan.program.target;
    let traits = traits_of(scan.file, statement);
    let gives_a_call = Traits::REFLECTS_COMMAND_NAMES | Traits::CURRENT_FRAME_INTROSPECTION;
    let lists = match &target.kind {
        Kind::Procedure(command) if traits.contains(gives_a_call) => {
            let at = statement.command.span.start();
            let mut procedures = scan.file.procedures();
            return match Scan::word(statement, 2) {
                "0" => procedures.any(|procedure| {
                    procedure.qualified_name == *command && contains(procedure.body_span, at)
                }),
                "-1" => procedures.any(|procedure| {
                    contains(procedure.body_span, at)
                        && calls(scan.program, command, key_tail(&procedure.qualified_name))
                }),
                _ => false,
            };
        }
        Kind::Procedure(_) => traits.contains(Traits::REFLECTS_COMMAND_NAMES),
        Kind::Cell(cell @ Cell::Shared(_)) => {
            let names_a_namespace = || Scan::word(statement, 2).contains("::");
            scan.lists_names(statement)
                && (names_a_namespace() || scan.can_see(cell, statement.command.span.start()))
        }
        Kind::Cell(Cell::Local { .. }) | Kind::Variable(_) => lists_the_variable(scan, statement),
        _ => false,
    };
    if !lists || scan.tells_no_name(statement) {
        return false;
    }
    let words = statement.command.argv.len();
    let has_a_wildcard = |text: &str| text.contains(['*', '?']);
    let pattern = Scan::word(statement, words.saturating_sub(1));
    if words < 3 || matches!(target.kind, Kind::Variable(_)) && !has_a_wildcard(pattern) {
        return true;
    }
    let finds_it = |pattern: &str| string_match(key_tail(pattern), &target.name);
    let fragments = statement.command.word_fragments.get(words - 1);
    let parts = fragments
        .into_iter()
        .flatten()
        .map(|part| match part.token.kind {
            TokenType::Esc | TokenType::Str => part.text.as_str(),
            _ => "*",
        });
    // `info commands $name` gives the name back that it gets.
    let is_wide = || {
        has_a_wildcard(pattern) || {
            let words = scan
                .file
                .statements
                .iter()
                .flat_map(|other| &other.command.texts);
            words
                .filter(|text| has_a_wildcard(text) && !text.contains(char::is_whitespace))
                .any(|text| finds_it(text))
        }
    };
    finds_it(&parts.collect::<String>()) && (!is_dynamic_word(pattern) || is_wide())
}

/// Whether the body of the procedure `caller` has a call of a command `name`.
fn calls(program: &Program<'_>, caller: &str, name: &str) -> bool {
    program.files.iter().any(|file| {
        let mut procedures = file.procedures();
        procedures.any(|procedure| {
            procedure.qualified_name == caller
                && program.statements(file).any(|statement| {
                    key_tail(statement.command.name()) == name
                        && contains(procedure.body_span, statement.command.span.start())
                })
        })
    })
}
