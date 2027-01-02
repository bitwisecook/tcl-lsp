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

//! Ways to the renamed thing on which its name comes from somewhere else: the
//! language gives the name of a method, a command moves, an empty value leaves
//! the next word as the command, or parts make the name.

use std::collections::{HashMap, HashSet};

use tcl_compiler::alias::{aliases_made, moved_command};
use tcl_compiler::naming::is_dynamic_word;
use tcl_compiler::segmenter::WordFragment;
use tcl_lexer::{Span, TokenType};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::spec::OoContextFact;
use tcl_registry::types::TclType;
use tcl_registry::{ArgRole, Traits};
use tcl_syntax::glob::string_match;
use tcl_syntax::naming::key_tail;

use super::Finding;
use super::callers::{
    ALONE, ENSEMBLE, HANDLER, ensembles_of, first, gives_a_new_text, has_methods,
};
use super::flow::{LazyFlow, Node, variables_in};
use super::leftovers::{Scan, arguments, is_object_word};
use super::ordinary::{Cell, PATTERN, traits_of};
use super::program::{File, Kind, Program, Statement};
use crate::definition::enclosing_class_at;
use crate::member_sites::contains;

const TOLD: &str = "the program uses the name of a method as a command here, and a method and a \
                    command have the renamed name";
const BUILT: &str = "the program puts a command name together here, and it can be the old name";
const VARIABLE: &str =
    "the program puts the name of a variable together here, and it can be the old name";
const JOINED: &str = "these parts make the old name";

/// A class or procedure with the name of a method, where the program runs a
/// name that it got as a method's: `[[self method] new]`.
pub(super) fn called_by_a_method_name(flow: &LazyFlow<'_, '_>) -> Option<Finding> {
    let program = flow.program;
    let name = program.target.name.as_str();
    let is_named = match &program.target.kind {
        Kind::Class(_) | Kind::Procedure(_) => is_a_method_name(program, name),
        Kind::Method(_) => is_a_command_name(program, name),
        _ => false,
    };
    if !is_named {
        return None;
    }
    let flow = flow.get();
    let asked = flow.asked.iter().filter(|(file, index, _)| {
        let known = &program.files[*file];
        tells_a_method(known, &known.statements[*index])
    });
    let mut start: Vec<Node> = asked.map(|(.., node)| node.clone()).collect();
    start.extend(flow.calls_of_methods());
    if !matches!(program.target.kind, Kind::Method(_)) {
        start.extend(flow.undefined_methods());
    }
    let reached = flow.reached(start);
    let places = reached.iter().filter_map(|node| match node {
        Node::Word(file, index, word) => Some((*file, *index, *word)),
        _ => None,
    });
    let runs = places.filter(|(file, index, word)| {
        let scan = Scan {
            program,
            file: &program.files[*file],
        };
        runs_a_value(&scan, &scan.file.statements[*index], *word)
    });
    let (file, index, word) = runs.min()?;
    Some(Finding {
        file,
        span: Some(program.files[file].statements[index].command.argv[word].span),
        reason: TOLD.to_owned(),
    })
}

/// Whether a method has the name, or a call gives it to an object.
fn is_a_method_name(program: &Program<'_>, name: &str) -> bool {
    program.files.iter().any(|file| {
        let scan = Scan { program, file };
        file.methods().any(|method| method.name == name)
            || file.statements.iter().any(|statement| {
                Scan::word(statement, 1) == name
                    && statement.definition.is_none()
                    && (scan.is_self(statement)
                        || is_object_word(statement.command.argv[0].kind)
                        || scan.receiver(statement).is_some())
            })
    })
}

fn is_a_command_name(program: &Program<'_>, name: &str) -> bool {
    let is_it = |known: &String| key_tail(known) == name;
    program.files.iter().any(|file| {
        let analysis = file.document.analysis;
        // drift-ok: any command of that name counts.
        analysis
            .all_procs
            .keys()
            .chain(analysis.all_classes.keys())
            .any(is_it)
    })
}

/// Whether the command gives the name of a method: `self method`.
fn tells_a_method(file: &File<'_>, statement: &Statement) -> bool {
    let asked = Scan::word(statement, 1);
    let spec = file.document.registry.get(statement.command.name());
    spec.is_some_and(|spec| {
        let mut facts = spec.oo_context_facts.iter();
        spec.traits.contains(Traits::TCLOO_INTROSPECTION)
            && !facts.any(|(word, fact)| *word == asked && *fact == OoContextFact::DefiningClass)
    })
}

/// Whether the value of the word is the command, or code, that the statement
/// runs.
fn runs_a_value(scan: &Scan<'_, '_>, statement: &Statement, word: usize) -> bool {
    if word == 0 {
        return is_object_word(statement.command.argv[0].kind);
    }
    let roles = [ArgRole::CommandName, ArgRole::CommandPrefix];
    scan.runs(statement, word) || scan.has_role(statement, word, &roles)
}

/// A call of an ensemble of the procedure by a name that it gets later:
/// `rename ens other; other sum`.
pub(super) fn through_a_moved_ensemble(program: &Program<'_>) -> Option<Finding> {
    let Kind::Procedure(command) = &program.target.kind else {
        return None;
    };
    let name = program.target.name.as_str();
    let moved = Names::of(program, ensembles_of(program, command))?;
    first(program, ENSEMBLE, |scan, statement| {
        let head = key_tail(statement.command.name());
        let called = Scan::word(statement, 1);
        let is_ours = !called.is_empty()
            && name.starts_with(called)
            && statement.definition.is_none()
            && !scan.file.is_edited(statement.command.argv[1].span);
        let is_moved = || {
            moved.names.contains(head)
                || moved.is_any && scan.file.document.registry.get(head).is_none()
        };
        (is_ours && is_moved()).then_some(1)
    })
}

/// The names that commands can have after all moves and aliases.
struct Names<'p> {
    names: HashSet<&'p str>,
    /// A new name is computed.
    is_any: bool,
}

impl<'p> Names<'p> {
    /// `None` if none of the commands gets another name.
    fn of(program: &'p Program<'_>, mut names: HashSet<&'p str>) -> Option<Self> {
        if names.is_empty() {
            return None;
        }
        let mut moves: Vec<(&str, &str)> = Vec::new();
        for file in &program.files {
            let registry = file.document.registry;
            for statement in program.statements(file) {
                let head = statement.command.name();
                let args = statement.command.texts.get(1..).unwrap_or_default();
                moves.extend(moved_command(registry, head, args));
                let aliases = aliases_made(registry, head, args).into_iter();
                moves.extend(aliases.filter_map(|(alias, target)| {
                    let word = |text: &str| args.iter().find(|arg| *arg == text);
                    Some((word(&target)?.as_str(), word(&alias)?.as_str()))
                }));
            }
        }
        let (own, mut is_any) = (names.len(), false);
        for _ in 0..moves.len() {
            let known = names.len();
            for (from, to) in &moves {
                if names.contains(key_tail(from)) {
                    is_any |= is_dynamic_word(to);
                    names.insert(key_tail(to));
                }
            }
            if names.len() == known {
                break;
            }
        }
        (names.len() > own || is_any).then_some(Self { names, is_any })
    }
}

/// `{*}$o name`, which calls the procedure if `o` is empty.
pub(super) fn behind_an_empty_value(program: &Program<'_>) -> Option<Finding> {
    let Kind::Procedure(_) = &program.target.kind else {
        return None;
    };
    first(program, ALONE, |scan, statement| {
        let command = &statement.command;
        let flags = command.expand_word.as_ref()?;
        let front = flags.iter().take_while(|flag| **flag).count();
        let is_computed = |word: usize| {
            is_dynamic_word(Scan::word(statement, word))
                && command.argv[word].kind != TokenType::Str
        };
        let is_ours = front > 0
            && statement.definition.is_none()
            && Scan::word(statement, front) == program.target.name
            && (0..front).all(is_computed)
            && scan.receiver(statement).is_none()
            && !scan.file.is_edited(command.argv[front].span);
        is_ours.then_some(front)
    })
}

/// A method that a channel calls, where a value makes the channel: `{*}$cc
/// [H new]` for a `cc` that holds `chan create write`.
pub(super) fn for_a_channel_made_elsewhere(program: &Program<'_>) -> Option<Finding> {
    let Kind::Method(family) = &program.target.kind else {
        return None;
    };
    let name = program.target.name.as_str();
    first(program, HANDLER, |scan, statement| {
        let registry = scan.file.document.registry;
        let sets = registry.handler_method_sets();
        // Every handler has the first two.
        let is_handler = sets
            .iter()
            .any(|set| set.contains(&name) && has_methods(program, family, &set[..2]));
        if !is_handler || statement.definition.is_some() {
            return None;
        }
        let texts = &statement.command.texts;
        if registry.takes_a_handler(&texts[0]) {
            let is_computed = texts.get(1).is_some_and(|word| is_dynamic_word(word));
            return is_computed.then_some(1);
        }
        (1..texts.len()).find(|word| {
            let first = texts[*word].split_whitespace().next();
            first.is_some_and(|first| registry.takes_a_handler(first))
                && !scan.has_role(statement, *word, &[ArgRole::Body])
        })
    })
}

/// `info vars w*`, where the pattern finds only one of the two names of a
/// local or an instance variable.
pub(super) fn listed_by_a_pattern(program: &Program<'_>, new_name: &str) -> Option<Finding> {
    let name = program.target.name.as_str();
    let loses_it = |pattern: &str| {
        pattern.contains(['*', '?', '['])
            && !pattern.contains(char::is_whitespace)
            && string_match(pattern, name) != string_match(pattern, new_name)
    };
    first(program, PATTERN, |scan, statement| {
        let file = scan.file;
        let word = statement.command.argv.len().checked_sub(1)?;
        if word < 2 || !lists_the_variable(scan, statement) {
            return None;
        }
        let pattern = Scan::word(statement, word);
        let is_written =
            statement.command.argv[word].kind == TokenType::Str || !is_dynamic_word(pattern);
        let finds_one = if is_written {
            loses_it(pattern)
        } else {
            let mut words = file
                .statements
                .iter()
                .flat_map(|other| &other.command.texts);
            is_object_word(statement.command.argv[word].kind) && words.any(|word| loses_it(word))
        };
        finds_one.then_some(word)
    })
}

/// Whether the command lists variables, and the renamed local or instance
/// variable can be among them.
pub(super) fn lists_the_variable(scan: &Scan<'_, '_>, statement: &Statement) -> bool {
    let file = scan.file;
    let offset = statement.command.span.start();
    let traits = traits_of(file, statement);
    // `info object vars $o w*`
    let lists_members = || {
        let registry = file.document.registry;
        registry.lists_member_names(statement.command.name(), &arguments(statement))
    };
    let lists_names = traits.contains(Traits::INTROSPECTS_BY_NAME)
        && !traits.contains(Traits::REFLECTS_COMMAND_NAMES);
    match &scan.program.target.kind {
        Kind::Cell(cell @ Cell::Local { .. }) => lists_names && scan.can_see(cell, offset),
        Kind::Variable(variable) => {
            let class = enclosing_class_at(file.document.analysis, offset);
            let is_inside = || {
                class.is_some_and(|class| scan.program.is_related(class, &variable.classes))
                    || !variable.of_object.is_empty()
            };
            lists_names && is_inside() || lists_members()
        }
        _ => false,
    }
}

/// Parts that one or more commands join to the old name: `append w da ta`.
pub(super) fn joined_from_parts(program: &Program<'_>) -> Option<Finding> {
    let name = program.target.name.as_str();
    if matches!(program.target.kind, Kind::Namespace(_) | Kind::Property(_)) {
        return None;
    }
    let in_one = first(program, JOINED, |scan, statement| {
        if !joins_its_words(scan, statement) {
            return None;
        }
        let words = 1..statement.command.argv.len();
        let parts: Vec<Option<&str>> = words.clone().map(|word| written(statement, word)).collect();
        let args = arguments(statement);
        let registry = scan.file.document.registry;
        let is_list = |argument: usize| {
            let hint = registry.arg_type_hint(statement.command.name(), &args, argument);
            hint.is_some_and(|hint| hint.expected == Some(TclType::List))
        };
        words.into_iter().find(|word| {
            let elements = parts[*word - 1].filter(|_| is_list(*word - 1));
            let elements = elements.map(|list| list.split_whitespace().map(Some).collect());
            let elements: Vec<Option<&str>> = elements.unwrap_or_default();
            make(&parts[*word - 1..], name)
                || (0..elements.len()).any(|at| make(&elements[at..], name))
        })
    });
    in_one.or_else(|| {
        let mut files = program.files.iter().enumerate();
        files.find_map(|(index, file)| {
            Some(Finding {
                file: index,
                span: Some(joined_in_a_variable(program, file)?),
                reason: JOINED.to_owned(),
            })
        })
    })
}

/// A call of the procedure whose name is put together in the call: `cmd_$c`.
pub(super) fn called_by_a_built_name(program: &Program<'_>) -> Option<Finding> {
    let Kind::Procedure(_) = program.target.kind else {
        return None;
    };
    first(program, BUILT, |scan, statement| {
        let head = statement.definition.is_none().then_some(0);
        let words = head.into_iter().chain(scan.computed_uses(statement));
        let name = program.target.name.as_str();
        words.into_iter().find(|word| {
            let fragments = statement.command.word_fragments.get(*word);
            fragments.is_some_and(|fragments| can_make(fragments, name))
        })
    })
}

/// A name of a variable that begins with the value of another one: `set w da;
/// set $w[string tolower TA] 9`.
pub(super) fn begins_with_a_value(flow: &LazyFlow<'_, '_>) -> Option<Finding> {
    let program = flow.program;
    if !matches!(program.target.kind, Kind::Cell(_)) {
        return None;
    }
    let name = program.target.name.as_str();
    let roles = [ArgRole::VarWrite, ArgRole::VarRead, ArgRole::VarCell];
    first(program, VARIABLE, |scan, statement| {
        (1..statement.command.argv.len()).find(|word| {
            let Some([start, rest @ ..]) = statement
                .command
                .word_fragments
                .get(*word)
                .map(Vec::as_slice)
            else {
                return false;
            };
            start.token.kind == TokenType::Var
                && rest.iter().any(|part| part.token.kind != TokenType::Esc)
                && scan.has_role(statement, *word, &roles)
                && scan.can_see_the_cell(statement)
                && variables_in(&start.text).iter().any(|variable| {
                    let writes = flow.get().writes.get(key_tail(variable));
                    writes.into_iter().flatten().any(|write| {
                        let statement = &program.files[write.file].statements[write.statement];
                        let value = write.value.and_then(|value| written(statement, value));
                        value.is_some_and(|value| {
                            !value.is_empty() && value.len() < name.len() && name.starts_with(value)
                        })
                    })
                })
        })
    })
}

/// Whether the word has a written and a computed part and can begin with the
/// command `name`, in any namespace.
fn can_make(fragments: &[WordFragment], name: &str) -> bool {
    let mut pattern = String::new();
    for fragment in fragments {
        let text = match fragment.token.kind {
            TokenType::Esc => fragment.text.as_str(),
            TokenType::Str => return false,
            _ => {
                pattern.push('*');
                continue;
            }
        };
        let text = if pattern.is_empty() {
            text.trim_start()
        } else {
            text
        };
        let first_word = text.split(char::is_whitespace).next().unwrap_or_default();
        for c in first_word.chars() {
            if matches!(c, '*' | '?' | '[' | ']' | '\\') {
                pattern.push('\\');
            }
            pattern.push(c);
        }
        if first_word.len() < text.len() {
            break;
        }
    }
    let last_part = key_tail(&pattern);
    last_part.contains('*') && last_part.contains(|c| c != '*') && string_match(last_part, name)
}

/// Whether the command makes one text from its words, as `append` does and
/// `lappend` doesn't.
fn joins_its_words(scan: &Scan<'_, '_>, statement: &Statement) -> bool {
    let spec = scan.file.document.registry.get(statement.command.name());
    let result = spec.and_then(|spec| spec.return_type_for_call(&arguments(statement)));
    statement.definition.is_none()
        && result == Some(TclType::String)
        && gives_a_new_text(scan, statement)
}

/// The text of a word without a computed part.
fn written(statement: &Statement, word: usize) -> Option<&str> {
    let text = Scan::word(statement, word);
    (statement.command.argv[word].kind == TokenType::Str || !is_dynamic_word(text)).then_some(text)
}

/// Whether two or more of `parts`, from the first one on, make `name`.
fn make(parts: &[Option<&str>], name: &str) -> bool {
    let mut rest = name;
    for (at, part) in parts.iter().enumerate() {
        let Some(after) = part.and_then(|part| rest.strip_prefix(part)) else {
            return false;
        };
        if after.is_empty() {
            return at > 0;
        }
        // An empty first part is no part of the name.
        if after.len() == name.len() {
            return false;
        }
        rest = after;
    }
    false
}

/// The last of the commands that give a variable the old name in parts: `set w
/// da; append w ta`.
fn joined_in_a_variable(program: &Program<'_>, file: &File<'_>) -> Option<Span> {
    let name = program.target.name.as_str();
    let scan = Scan { program, file };
    let registry = file.document.registry;
    let bodies: Vec<Span> = (file.procedures().map(|procedure| procedure.body_span))
        .chain(file.methods().map(|method| method.body_span))
        .collect();
    let mut statements: Vec<&Statement> = program.statements(file).collect();
    statements.sort_by_key(|statement| statement.command.span.start());
    // The parts that are not empty. `None` if one of them is computed, or if
    // they are longer than the name, which no later part can change.
    let mut values: HashMap<(Option<u32>, &str), Option<Vec<&str>>> = HashMap::new();
    for statement in statements {
        let spec = registry.get(statement.command.name());
        let appends = match spec.and_then(|spec| spec.lowering_hook) {
            Some(LoweringHookId::Set) => false,
            Some(LoweringHookId::AppendOrLappend) if joins_its_words(&scan, statement) => true,
            _ => continue,
        };
        let words = statement.command.argv.len();
        if words < 3 {
            continue;
        }
        let at = statement.command.span.start();
        let inside = bodies.iter().filter(|body| contains(**body, at));
        let body = inside.map(|body| body.start()).max();
        let added: Option<Vec<&str>> = (2..words)
            .map(|word| written(statement, word))
            .filter(|part| *part != Some(""))
            .collect();
        let value = values.entry((body, Scan::word(statement, 1)));
        if appends {
            let value = value.or_insert_with(|| Some(Vec::new()));
            *value = value
                .take()
                .zip(added)
                .map(|(value, added)| [value, added].concat())
                .filter(|parts| parts.iter().map(|part| part.len()).sum::<usize>() <= name.len());
            let parts = value.iter().filter(|parts| parts.len() > 1);
            if parts.map(|parts| parts.concat()).any(|text| text == name) {
                return Some(statement.command.argv[words - 1].span);
            }
        } else {
            value.insert_entry(added);
        }
    }
    None
}
