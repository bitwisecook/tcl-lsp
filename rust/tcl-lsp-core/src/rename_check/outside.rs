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
//! user or the command line. No text of the program shows that name, so the
//! call that uses it is what forbids the rename.

use tcl_registry::special_vars::is_readable_at_startup;
use tcl_registry::taint::is_taint_source;

use super::Finding;
use super::flow::{Flow, Node, TOP};
use super::leftovers::{Scan, arguments, is_object_word};
use super::program::{Kind, Program};

const FROM_OUTSIDE: &str = "the program takes the name of the method that it calls here from \
                            input, a file or a variable that Tcl sets";

/// The first call of a method whose name can come from outside.
pub(super) fn find(program: &Program<'_>) -> Option<Finding> {
    let calls = computed_calls(program);
    if calls.is_empty() {
        return None;
    }
    let flow = Flow::of(program);
    let reached = flow.reached(inputs(&flow));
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
    let set_by_tcl = flow.variables.iter().filter(|node| {
        matches!(node, Node::Variable(scope, name)
            if scope.is_none_or(|scope| scope == TOP) && is_readable_at_startup(name, None))
    });
    let mut inputs: Vec<Node> = set_by_tcl.cloned().collect();
    for (file, known) in flow.program.files.iter().enumerate() {
        for (index, statement) in known.statements.iter().enumerate() {
            let command = &statement.command;
            let registry = known.document.registry;
            if !is_taint_source(registry, command.name(), &arguments(statement), None) {
                continue;
            }
            // `[gets $file]` in a word, and `gets $file line`.
            let around = flow.places[file].get(&index);
            inputs.extend(around.map(|(outer, word)| Node::Word(file, *outer, *word)));
            inputs.extend((1..command.argv.len()).map(|word| Node::Word(file, index, word)));
        }
    }
    inputs
}
