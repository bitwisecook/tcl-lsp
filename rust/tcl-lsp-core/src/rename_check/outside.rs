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

//! The program can take the name of a method from outside: from a file, the
//! user, the command line or a command that no code of the program describes.
//! No text of the program shows that name, so the call that uses it is what
//! forbids the rename.

use std::collections::HashSet;

use tcl_compiler::side_effects::classify_side_effects;
use tcl_registry::Traits;
use tcl_registry::special_vars::is_readable_at_startup;
use tcl_registry::taint::is_taint_source;

use super::Finding;
use super::flow::{Flow, Node, TOP, WRITTEN, bare_name, raises_an_error, runs_a_body};
use super::leftovers::{Scan, arguments, is_object_word};
use super::program::{Kind, Program, Statement};

const FROM_OUTSIDE: &str = "the program takes the name of the method that it calls here from \
                            input, a file or a variable that Tcl sets";

/// The first call of a method whose name can come from outside.
pub(super) fn find(program: &Program<'_>) -> Option<Finding> {
    let calls = computed_calls(program);
    if calls.is_empty() {
        return None;
    }
    let flow = Flow::of(program);
    let mut reached = flow.reached(inputs(&flow));
    let messages = caught_messages(&flow, &reached);
    if !messages.is_empty() {
        reached.extend(flow.reached(messages));
    }
    let (file, index) = calls
        .into_iter()
        .find(|(file, index)| reached.contains(&Node::Word(*file, *index, 1)))?;
    let command = &program.files[file].statements[index].command;
    Some(Finding {
        file,
        span: Some(command.argv[1].span),
        reason: FROM_OUTSIDE.to_owned(),
    })
}

/// The statements that call a computed method on an object of the renamed
/// method's class. Without a known class it can be any command.
fn computed_calls(program: &Program<'_>) -> Vec<(usize, usize)> {
    if !matches!(program.target.kind, Kind::Method(_)) {
        return Vec::new();
    }
    let mut calls = Vec::new();
    for (index, file) in program.files.iter().enumerate() {
        let scan = Scan { program, file };
        for (at, statement) in file.statements.iter().enumerate() {
            let command = &statement.command;
            let is_object = || {
                let place = command.span.start();
                is_object_word(command.argv[0].kind)
                    && file.document.receiver(command.name(), place).is_some()
            };
            if (scan.is_self(statement) || is_object())
                && scan.computed_uses(statement).contains(&1)
            {
                calls.push((index, at));
            }
        }
    }
    calls
}

/// Where a value from outside comes in.
fn inputs(flow: &Flow<'_, '_>) -> Vec<Node> {
    let written: HashSet<&Node> = flow.edges.values().flatten().collect();
    let callables = flow.procedures.values().flatten().chain(&flow.methods);
    let parameters: HashSet<Node> = callables
        .flat_map(|known| {
            let names = known.parameters.iter();
            names.map(|name| flow.variable(known.scope, name))
        })
        .collect();
    let is_from_outside = |node: &&Node| {
        let Node::Variable(scope, name) = node else {
            return false;
        };
        let is_set_by_tcl =
            scope.is_none_or(|scope| scope == TOP) && is_readable_at_startup(name, None);
        // A variable that no code of the program sets.
        is_set_by_tcl || !written.contains(node) && !parameters.contains(node)
    };
    let mut inputs: Vec<Node> = flow
        .variables
        .iter()
        .filter(is_from_outside)
        .cloned()
        .collect();
    for (file, known) in flow.program.files.iter().enumerate() {
        let scan = Scan {
            program: flow.program,
            file: known,
        };
        for (index, statement) in known.statements.iter().enumerate() {
            let command = &statement.command;
            let registry = known.document.registry;
            if is_taint_source(registry, command.name(), &arguments(statement), None) {
                inputs.extend((1..command.argv.len()).map(|word| Node::Word(file, index, word)));
            } else if !gives_unknown_values(flow, &scan, statement) {
                continue;
            }
            let around = flow.places[file].get(&index);
            inputs.extend(around.map(|(outer, word)| Node::Word(file, *outer, *word)));
            inputs.extend(flow.results.get(&(file, index)).cloned());
        }
    }
    inputs.retain(|node| *node != Node::Nowhere);
    inputs
}

/// Whether the result of the command can be a text that neither its words nor
/// the code of the program shows.
fn gives_unknown_values(flow: &Flow<'_, '_>, scan: &Scan<'_, '_>, statement: &Statement) -> bool {
    let command = &statement.command;
    let head = command.name();
    let document = scan.file.document;
    let place = command.span.start();
    let is_known = flow
        .procedures
        .contains_key(tcl_syntax::naming::key_tail(head))
        || statement.definition.is_some()
        || scan.is_self(statement)
        || document.receiver(head, place).is_some();
    if is_known || scan.tells_no_name(statement) {
        return false;
    }
    let Some(spec) = document.registry.get(head) else {
        return true;
    };
    let traits = super::ordinary::traits_of(scan.file, statement);
    // `subst {$name}`: the text of the word isn't the value.
    if traits.contains(Traits::PERFORMS_SUBSTITUTION) {
        return true;
    }
    let words = 1..command.argv.len();
    let follows_its_words = spec.definition_body.is_some()
        || traits.contains(Traits::TCLOO_NEXT_CHAIN)
        || scan.leaves_script(statement)
        || runs_a_body(scan, statement)
        || words
            .clone()
            .any(|word| scan.runs(statement, word) || scan.has_role(statement, word, &WRITTEN));
    !follows_its_words
        && !classify_side_effects(document.registry, head, &command.texts[1..], None, None).pure
}

/// The variables that get the message of an error, if a message can hold one of
/// the `reached` values.
fn caught_messages(flow: &Flow<'_, '_>, reached: &HashSet<Node>) -> Vec<Node> {
    let files = || flow.program.files.iter().enumerate();
    let raises = files().any(|(file, known)| {
        let registry = known.document.registry;
        known
            .statements
            .iter()
            .enumerate()
            .any(|(index, statement)| {
                let mut words = 1..statement.command.argv.len();
                raises_an_error(registry, statement.command.name(), &arguments(statement))
                    && words.any(|word| reached.contains(&Node::Word(file, index, word)))
            })
    });
    if !raises {
        return Vec::new();
    }
    let mut messages = Vec::new();
    for (file, known) in files() {
        let scan = Scan {
            program: flow.program,
            file: known,
        };
        for statement in &known.statements {
            let traits = super::ordinary::traits_of(known, statement);
            if !runs_a_body(&scan, statement) || traits.contains(Traits::HAS_LOOP_BODY) {
                continue;
            }
            let scope = flow.scope_at(file, statement.command.span.start());
            let words = (1..statement.command.argv.len())
                .filter(|word| scan.has_role(statement, *word, &WRITTEN));
            messages.extend(
                words.map(|word| flow.variable(scope, &bare_name(&statement.command.texts[word]))),
            );
        }
    }
    messages
}
