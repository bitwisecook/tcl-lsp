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

//! A program can ask for the name of the running method or class and compute
//! something from its characters, such as its length. No text shows that name,
//! so the place that computes is what forbids the rename.

use tcl_lexer::Span;
use tcl_registry::spec::OoContextFact;
use tcl_registry::traits::Traits;
use tcl_registry::types::TclType;

use super::Finding;
use super::flow::{Flow, Node};
use super::leftovers::{Scan, arguments};
use super::program::{File, Kind, Program};

const MEASURED: &str = "the program computes something from the characters of the name, which \
                        the language gives it";

/// The first word that computes something from the renamed name.
pub(super) fn find(program: &Program<'_>) -> Option<Finding> {
    let scans = || program.files.iter().map(|file| Scan { program, file });
    if !scans().any(|scan| scan.file.statements.iter().any(|at| scan.tells_a_name(at))) {
        return None;
    }
    let flow = Flow::of(program);
    let places = flow.asked.iter().filter_map(|(file, index, start)| {
        let own = gives_renamed_name(&flow, *file, *index)?;
        flow.reached([start.clone()])
            .into_iter()
            .filter(|node| own || node != start)
            .filter_map(|node| measured(program, &node))
            .min_by_key(|finding| (finding.file, finding.span.map(Span::start)))
    });
    places.min_by_key(|finding| (finding.file, finding.span.map(Span::start)))
}

/// Whether the statement gives the renamed name itself, and not only a list
/// that can hold it. `None` when it gives no name of the renamed kind.
fn gives_renamed_name(flow: &Flow<'_, '_>, file: usize, index: usize) -> Option<bool> {
    let program = flow.program;
    let known = &program.files[file];
    let statement = &known.statements[index];
    let at = statement.command.span.start();
    let spec = known.document.registry.get(statement.command.name())?;
    let asked = Scan::word(statement, 1);
    let mut facts = spec.oo_context_facts.iter();
    let of_own_class =
        facts.any(|(word, fact)| *word == asked && *fact == OoContextFact::DefiningClass);
    let (_, body) = flow.scope_at(file, at);
    match &program.target.kind {
        Kind::Method(_) if of_own_class => None,
        Kind::Method(_) => {
            let mut methods = known.methods();
            Some(methods.any(|method| {
                method.body_span.start() == body && known.is_edited(method.name_span)
            }))
        }
        Kind::Class(class) if of_own_class => {
            // The class of a body that is reopened here can stand elsewhere.
            let is_other = known.document.analysis.all_classes.values().any(|owner| {
                owner.qualified_name != *class
                    && File::methods_of(owner).any(|method| method.body_span.start() == body)
            });
            (!is_other).then_some(true)
        }
        Kind::Class(_) => Some(!spec.traits.contains(Traits::TCLOO_INTROSPECTION)),
        _ => None,
    }
}

/// The word, if the command makes a number or a truth value from its
/// characters.
fn measured(program: &Program<'_>, node: &Node) -> Option<Finding> {
    let Node::Word(file, index, word) = *node else {
        return None;
    };
    let known = &program.files[file];
    let scan = Scan {
        program,
        file: known,
    };
    let statement = &known.statements[index];
    let command = &statement.command;
    let hint = known.document.registry.arg_type_hint(
        command.name(),
        &arguments(statement),
        word.checked_sub(1)?,
    )?;
    (hint.expected == Some(TclType::String) && scan.tells_no_name(statement)).then(|| Finding {
        file,
        span: Some(command.argv[word].span),
        reason: MEASURED.to_owned(),
    })
}
