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

//! Calls of the renamed name at which no other check looks: Tcl makes them
//! itself, or the word or the object of the call is only a value.

use std::collections::HashSet;

use tcl_compiler::analyser::types::EnsembleTable;
use tcl_compiler::naming::is_dynamic_word;
use tcl_lexer::TokenType;
use tcl_registry::Traits;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::types::TclType;
use tcl_syntax::backslash::decode_bytes;
use tcl_syntax::naming::{key_tail, qualify};

use super::flow::{Flow, LazyFlow, Node};
use super::leftovers::{Scan, arguments, is_object_word};
use super::program::{Family, File, Kind, Program, Statement};
use super::{Finding, has_word};
use crate::definition::MethodBucket;
use crate::member_sites::contains;

pub(super) const HANDLER: &str =
    "Tcl calls the method by this name, because the object handles a channel";
const ESCAPED: &str = "this word is the old name, written with a backslash";
const BUILT: &str = "this calls a method of the renamed one's class whose name is computed";
pub(super) const ENSEMBLE: &str =
    "this can call the procedure through an ensemble whose name is a value";
pub(super) const ALONE: &str = "this calls the procedure if the words in front of it are empty";

pub(super) fn first(
    program: &Program<'_>,
    reason: &str,
    word: impl Fn(&Scan<'_, '_>, &Statement) -> Option<usize>,
) -> Option<Finding> {
    program.files.iter().enumerate().find_map(|(index, file)| {
        let scan = Scan { program, file };
        program.statements(file).find_map(|statement| {
            let word = word(&scan, statement)?;
            Some(Finding {
                file: index,
                span: Some(statement.command.argv[word].span),
                reason: reason.to_owned(),
            })
        })
    })
}

/// An object of the class whose methods a channel calls: `chan create`.
pub(super) fn handles_a_channel(program: &Program<'_>) -> Option<Finding> {
    let Kind::Method(family) = &program.target.kind else {
        return None;
    };
    let name = program.target.name.as_str();
    first(program, HANDLER, |scan, statement| {
        let args = arguments(statement);
        let head = statement.command.name();
        let registry = scan.file.document.registry;
        let methods = registry.handler_methods(head, &args);
        if statement.definition.is_some() || !methods.contains(&name) {
            return None;
        }
        let (argument, _) = registry.command_prefixes(head, &args).into_iter().next()?;
        let object = args.get(argument)?;
        let offset = statement.command.argv[argument + 1].span.start();
        let is_ours = match scan.file.document.receiver(object, offset) {
            Some((class, bucket)) => {
                bucket == family.bucket && program.is_related(&class, &family.classes)
            }
            // Every handler has these two.
            None => is_dynamic_word(object) && has_methods(program, family, &methods[..2]),
        };
        is_ours.then_some(argument + 1)
    })
}

pub(super) fn has_methods(program: &Program<'_>, family: &Family, names: &[&str]) -> bool {
    let mut classes = program.hierarchy.classes.iter();
    classes.any(|(class_q, class)| {
        program.is_related(class_q, &family.classes)
            && names.iter().all(|name| class.methods.contains_key(*name))
    })
}

/// The old name in a form that no search for it finds: `na\x6de`.
pub(super) fn written_with_a_backslash(program: &Program<'_>) -> Option<Finding> {
    let name = program.target.name.as_str();
    let is_method = matches!(program.target.kind, Kind::Method(_));
    first(program, ESCAPED, |scan, statement| {
        statement.command.argv.iter().position(|word| {
            let text = scan.file.text(word.span).trim_matches('"');
            if !text.contains('\\') {
                return false;
            }
            let is_plain = word.kind != TokenType::Str;
            is_method && is_plain && decode_bytes(text.as_bytes()) == name.as_bytes()
                || is_code_for(text, is_plain, name)
        })
    })
}

/// Whether `subst` or `eval` can read `name` in the word where it is written
/// with the numbers of characters. Tcl has replaced `\\` in a plain word then.
fn is_code_for(text: &str, is_plain: bool, name: &str) -> bool {
    let has_a_number = |text: &str| {
        text.match_indices('\\').any(|(at, _)| {
            text[at + 1..].starts_with(|c: char| matches!(c, 'x' | 'u' | 'U' | '0'..='7'))
        })
    };
    let text = if is_plain {
        text.replace("\\\\", "\\")
    } else {
        text.to_owned()
    };
    has_a_number(&text)
        && !has_word(&text, name)
        && has_word(
            &String::from_utf8_lossy(&decode_bytes(text.as_bytes())),
            name,
        )
}

/// A call on a value that can be an object of the class or an ensemble of the
/// procedure.
pub(super) fn reached_by_a_value(flow: &LazyFlow<'_, '_>) -> Option<Finding> {
    match &flow.program.target.kind {
        Kind::Method(family) => calls_a_built_name(flow, family),
        Kind::Procedure(command) => calls_through_a_value(flow, command),
        _ => None,
    }
}

/// The words in which `is_start` finds something, and all that they reach.
fn reached_from(
    flow: &Flow<'_, '_>,
    is_start: impl Fn(&Scan<'_, '_>, &Statement, usize) -> bool,
) -> HashSet<Node> {
    let program = flow.program;
    let mut start = Vec::new();
    for (index, file) in program.files.iter().enumerate() {
        let scan = Scan { program, file };
        for (at, statement) in program.statements(file).enumerate() {
            let words = 0..statement.command.argv.len();
            let words = words.filter(|word| is_start(&scan, statement, *word));
            start.extend(words.map(|word| Node::Word(index, at, word)));
        }
    }
    flow.reached(start)
}

/// The first statement for which `is_call` holds and whose first word is among
/// `reached`.
fn called_by(
    program: &Program<'_>,
    reached: &HashSet<Node>,
    reason: &str,
    is_call: impl Fn(&Scan<'_, '_>, &Statement) -> bool,
) -> Option<Finding> {
    program.files.iter().enumerate().find_map(|(index, file)| {
        let scan = Scan { program, file };
        let mut statements = program.statements(file).enumerate();
        let (_, statement) = statements.find(|(at, statement)| {
            reached.contains(&Node::Word(index, *at, 0)) && is_call(&scan, statement)
        })?;
        Some(Finding {
            file: index,
            span: Some(statement.command.argv[1].span),
            reason: reason.to_owned(),
        })
    })
}

/// `[make] $m` and `$o $m`, where no class is known for the object, one of the
/// renamed method's can reach it, and the name is put together.
fn calls_a_built_name(flow: &LazyFlow<'_, '_>, family: &Family) -> Option<Finding> {
    let program = flow.program;
    if family.bucket != MethodBucket::Instance {
        return None;
    }
    let is_call = |scan: &Scan<'_, '_>, statement: &Statement| {
        let argv = &statement.command.argv;
        let is_value = |word: usize| argv.get(word).is_some_and(|word| is_object_word(word.kind));
        let may_be_ours = |receiver: Option<(String, _)>| {
            receiver.is_none_or(|(class, _)| program.is_related(&class, &family.classes))
        };
        statement.definition.is_none()
            && (is_value(0) && is_value(1) || can_end_as(statement, &program.target.name))
            && may_be_ours(scan.receiver(statement))
    };
    let has_call = |file: &File<'_>| {
        let scan = Scan { program, file };
        file.statements.iter().any(|one| is_call(&scan, one))
    };
    if !program.files.iter().any(has_call) {
        return None;
    }
    let flow = flow.get();
    let objects = reached_from(flow, |scan, statement, word| {
        let span = statement.command.argv[word].span;
        scan.file.statements.iter().any(|made| {
            contains(span, made.command.span.start())
                && made.command.span != statement.command.span
                && makes_an_object(scan, made, family)
        })
    });
    let built = reached_from(flow, puts_together);
    program.files.iter().enumerate().find_map(|(index, file)| {
        let scan = Scan { program, file };
        let mut statements = program.statements(file).enumerate();
        let (_, statement) = statements.find(|(at, statement)| {
            is_call(&scan, statement)
                && if can_end_as(statement, &program.target.name) {
                    objects.contains(&Node::Word(index, *at, 0))
                        || scan.receiver(statement).is_some()
                } else {
                    objects.contains(&Node::Word(index, *at, 0))
                        && built.contains(&Node::Word(index, *at, 1))
                }
        })?;
        Some(Finding {
            file: index,
            span: Some(statement.command.argv[1].span),
            reason: BUILT.to_owned(),
        })
    })
}

/// Whether the first argument is put together from a value and characters that
/// fit `name`: `sp$m` for `speak`.
fn can_end_as(statement: &Statement, name: &str) -> bool {
    let Some(word) = statement.command.argv.get(1) else {
        return false;
    };
    let text = Scan::word(statement, 1);
    if word.kind == TokenType::Str || is_object_word(word.kind) || !is_dynamic_word(text) {
        return false;
    }
    let front = text.find(['$', '[']).map_or(text, |at| &text[..at]);
    let back = text.rfind(['}', ']', ')']).map_or("", |at| &text[at + 1..]);
    let back = if back.contains('$') { "" } else { back };
    front.len() + back.len() < name.len() && name.starts_with(front) && name.ends_with(back)
}

/// A subcommand that is a shorter form of the name, behind a value that can be
/// an ensemble of the procedure: `$o su` for `sum`.
pub(super) fn shortened_for_an_ensemble(flow: &LazyFlow<'_, '_>) -> Option<Finding> {
    let program = flow.program;
    let Kind::Procedure(command) = &program.target.kind else {
        return None;
    };
    if ensembles_of(program, command).is_empty() {
        return None;
    }
    let name = program.target.name.as_str();
    let is_short = |word: &str| !word.is_empty() && word != name && name.starts_with(word);
    let flow = flow.get();
    let ends = flow.ends_of_ensembles();
    if ends.is_empty() {
        return None;
    }
    let short = reached_from(flow, |_, statement, word| {
        word > 0 && Scan::word(statement, word).split_whitespace().any(is_short)
    });
    let found = ends.iter().filter(|end| short.contains(end));
    let places = found.filter_map(|end| match end {
        Node::Word(file, index, word) => Some((*file, *index, *word)),
        _ => None,
    });
    let (file, index, word) = places.min()?;
    Some(Finding {
        file,
        span: Some(program.files[file].statements[index].command.argv[word].span),
        reason: ENSEMBLE.to_owned(),
    })
}

/// Whether the word is a text that a value and other characters make, or an
/// argument of a command that gives a text, as `append` and `format` do.
fn puts_together(scan: &Scan<'_, '_>, statement: &Statement, word: usize) -> bool {
    let command = &statement.command;
    let (kind, text) = (command.argv[word].kind, Scan::word(statement, word));
    let is_mixed = is_dynamic_word(text) && kind != TokenType::Str && !is_object_word(kind);
    is_mixed || word > 0 && gives_a_new_text(scan, statement)
}

pub(super) fn gives_a_new_text(scan: &Scan<'_, '_>, statement: &Statement) -> bool {
    let spec = scan.file.document.registry.get(statement.command.name());
    spec.is_some_and(|spec| {
        let operation = spec.resolve_subcommand(Scan::word(statement, 1));
        let is_pure =
            spec.traits.contains(Traits::PURE) || operation.is_some_and(|operation| operation.pure);
        let result = spec.return_type_for_call(&arguments(statement));
        spec.lowering_hook == Some(LoweringHookId::AppendOrLappend)
            || is_pure && result == Some(TclType::String)
    })
}

fn makes_an_object(scan: &Scan<'_, '_>, statement: &Statement, family: &Family) -> bool {
    let registry = scan.file.document.registry;
    statement.definition.is_none()
        && registry.is_manufacturer_method(Scan::word(statement, 1))
        && scan.receiver(statement).is_some_and(|(class, side)| {
            side == MethodBucket::Class && scan.program.is_related(&class, &family.classes)
        })
}

/// `$o name`, where `o` can hold the name of an ensemble of the procedure.
fn calls_through_a_value(flow: &LazyFlow<'_, '_>, command: &str) -> Option<Finding> {
    let program = flow.program;
    let is_kept = |scan: &Scan<'_, '_>, statement: &Statement| {
        let called = statement.command.argv.get(1);
        called.is_some_and(|word| !scan.file.is_edited(word.span))
            && statement.definition.is_none()
            && Scan::word(statement, 1) == program.target.name
            && is_object_word(statement.command.argv[0].kind)
            && scan.receiver(statement).is_none()
    };
    let has_call = |file: &File<'_>| {
        let scan = Scan { program, file };
        file.statements.iter().any(|one| is_kept(&scan, one))
    };
    if !program.files.iter().any(has_call) {
        return None;
    }
    let flow = flow.get();
    let ensembles = ensembles_of(program, command);
    let named = reached_from(flow, |_, statement, word| {
        // A text can hold a script: `{return ens}`.
        let is_end = |c: char| c.is_whitespace() || "{}[]\";".contains(c);
        let mut names = Scan::word(statement, word).split(is_end);
        names.any(|name| ensembles.contains(&key_tail(name)))
    });
    called_by(program, &named, ENSEMBLE, is_kept)
}

/// The last name parts of the ensembles that can call `command`.
pub(super) fn ensembles_of<'p>(program: &'p Program<'_>, command: &str) -> HashSet<&'p str> {
    let namespace = command.strip_suffix(program.target.name.as_str());
    let namespace = namespace.map(|front| front.trim_end_matches(':'));
    let files = program.files.iter();
    files
        .flat_map(|file| &file.document.analysis.ensembles)
        .filter(|record| match &record.table {
            EnsembleTable::Exports(exporting) => Some(exporting.trim_end_matches(':')) == namespace,
            EnsembleTable::Explicit(entries) => {
                (entries.iter()).any(|(_, entry)| qualify("::", &entry.target) == command)
            }
        })
        .map(|record| key_tail(&record.ensemble))
        .collect()
}
