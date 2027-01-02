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

use tcl_compiler::naming::is_dynamic_word;
use tcl_lexer::Span;
use tcl_registry::ArgRole;
use tcl_registry::spec::OoContextFact;
use tcl_registry::traits::Traits;
use tcl_registry::types::TclType;
use tcl_syntax::glob::string_match;
use tcl_syntax::naming::key_tail;

use super::Finding;
use super::flow::{Flow, LazyFlow, Node};
use super::leftovers::{Scan, arguments};
use super::program::{File, Kind, Program, Statement};

const MEASURED: &str = "the program computes something from the characters of the name, which \
                        the language gives it";

/// The first word that computes something from the renamed name.
pub(super) fn find(flow: &LazyFlow<'_, '_>, new_name: &str) -> Option<Finding> {
    let program = flow.program;
    let scans = || program.files.iter().map(|file| Scan { program, file });
    if !scans().any(|scan| scan.file.statements.iter().any(|at| scan.tells_a_name(at))) {
        return None;
    }
    let flow = flow.get();
    let asked: Vec<(&Node, bool)> = (flow.asked.iter())
        .filter_map(|(file, index, start)| {
            let own = gives_renamed_name(flow, (*file, *index), new_name)?;
            Some((start, own))
        })
        .collect();
    let starts = |but: Option<&Node>| -> Vec<Node> {
        let starts = asked.iter().map(|(start, _)| *start);
        starts
            .filter(|start| Some(*start) != but)
            .cloned()
            .collect()
    };
    let reached = flow.reached(starts(None));
    let mut places: Vec<(Finding, &Node)> = (reached.iter())
        .filter_map(|node| Some((measured(program, node)?, node)))
        .collect();
    places.sort_unstable_by_key(|(finding, _)| (finding.file, finding.span.map(Span::start)));
    // A list that only can hold the name says nothing by its own length.
    let gets_it = |node: &Node| {
        let mut own = asked.iter().filter(|(start, _)| *start == node);
        let is_list = own.clone().next().is_some() && own.all(|(_, own)| !own);
        !is_list || flow.reached(starts(Some(node))).contains(node)
    };
    let mut places = places.into_iter();
    places
        .find(|(_, node)| gets_it(node))
        .map(|(finding, _)| finding)
}

/// Whether the statement gives the renamed name itself, and not only a list
/// that can hold it. `None` when it gives no name of the renamed kind.
pub(super) fn gives_renamed_name(
    flow: &Flow<'_, '_>,
    (file, index): (usize, usize),
    new_name: &str,
) -> Option<bool> {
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
        Kind::Class(class) => {
            let scan = Scan {
                program,
                file: known,
            };
            (!looks_up_others(&scan, statement, [key_tail(class), new_name]))
                .then(|| !spec.traits.contains(Traits::TCLOO_INTROSPECTION))
        }
        _ => None,
    }
}

/// Whether the command finds no command with one of `names`: it looks for other
/// ones, as `info commands ::app::_*` does.
fn looks_up_others(scan: &Scan<'_, '_>, statement: &Statement, names: [&str; 2]) -> bool {
    let words = 1..statement.command.argv.len();
    let mut probes =
        words.filter(|word| scan.has_role(statement, *word, &[ArgRole::CommandNameProbe]));
    let Some(pattern) = probes.next().map(|word| Scan::word(statement, word)) else {
        return false;
    };
    !is_dynamic_word(pattern)
        && !pattern.contains('\\')
        && !names
            .iter()
            .any(|name| string_match(key_tail(pattern), name))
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
