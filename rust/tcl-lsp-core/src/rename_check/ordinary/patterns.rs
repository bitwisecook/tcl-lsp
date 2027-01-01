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

//! Patterns that find the old name in what the program lists, and not the new
//! one: `string match w* $name` for a `name` from `info procs`.

use super::Cell;
use crate::rename_check::Finding;
use crate::rename_check::flow::Flow;
use crate::rename_check::leftovers::arguments;
use crate::rename_check::program::{File, Kind, Program, Statement};
use tcl_compiler::naming::is_dynamic_word;
use tcl_lexer::TokenType;
use tcl_regex::defs::REG_ADVANCED;
use tcl_regex::{ExecOutcome, Regex};
use tcl_registry::CaseMatchMode;
use tcl_registry::patterns::PatternType;
use tcl_syntax::case_list::{CaseListShape, split_case_list};
use tcl_syntax::glob::string_match;

pub(in crate::rename_check) const PATTERN: &str = "this pattern finds only one of the two names";

/// The patterns that `statement` compares a value with, each with the index of
/// its word.
fn patterns_of(file: &File<'_>, statement: &Statement) -> Vec<(usize, PatternType, String)> {
    let command = &statement.command;
    let registry = file.document.registry;
    let query = Some(file.document.dialect.surface_query());
    let args = arguments(statement);
    let is_written = |index: &usize| {
        let word = &command.texts[*index];
        command.argv[*index].kind == TokenType::Str || !is_dynamic_word(word)
    };
    let mut found: Vec<(usize, PatternType, String)> = registry
        .pattern_args_for_dialect(command.name(), &args, query)
        .into_iter()
        .map(|pattern| (usize::from(pattern.index) + 1, pattern.kind))
        .filter(|(index, _)| *index < command.argv.len() && is_written(index))
        .map(|(index, kind)| (index, kind, command.texts[index].clone()))
        .collect();
    let Some((spec, case)) = registry.case_invocation(command.name(), &args, query) else {
        return found;
    };
    let kind = match case.mode {
        CaseMatchMode::Glob => PatternType::Glob,
        CaseMatchMode::Regexp => PatternType::Regex,
        CaseMatchMode::Exact | CaseMatchMode::Other => return found,
    };
    if let Some(list) = case.clause_list_index {
        let shape = CaseListShape {
            clause_flags: spec.clause_flags,
            clause_value_flags: spec.clause_value_flags,
        };
        let clauses = split_case_list(args[list], &shape);
        let patterns = clauses.into_iter().filter_map(|clause| {
            let range = clause.pattern?.content_range();
            args[list].get(range).map(str::to_owned)
        });
        found.extend(patterns.map(|pattern| (list + 1, kind, pattern)));
    } else if let Some(start) = case.inline_clause_start {
        let clauses = spec.inline_clauses(&args, start).unwrap_or_default();
        let words = clauses.iter().map(|clause| clause.pattern_index + 1);
        found.extend(
            words
                .filter(is_written)
                .map(|index| (index, kind, command.texts[index].clone())),
        );
    }
    found
}

/// Whether `pattern` finds `name`, or `None` for a pattern that isn't valid.
fn finds(kind: PatternType, pattern: &str, name: &str) -> Option<bool> {
    if kind == PatternType::Glob {
        return Some(string_match(pattern, name));
    }
    let regex = Regex::compile_str(pattern, REG_ADVANCED).ok()?;
    let subject: Vec<u32> = name.chars().map(u32::from).collect();
    Some(matches!(
        regex.exec(&subject, 0, 0),
        ExecOutcome::Matched(_)
    ))
}

/// A pattern that is compared with listed names and finds the old name only, or
/// the new one only.
pub(in crate::rename_check) fn compared_pattern_loses_it(
    program: &Program<'_>,
    new_name: &str,
) -> Option<Finding> {
    let old = program.target.name.as_str();
    let namespace = match &program.target.kind {
        Kind::Procedure(name) | Kind::Namespace(name) | Kind::Cell(Cell::Shared(name)) => {
            name.strip_suffix(old)?
        }
        Kind::Cell(Cell::Local { .. }) => "",
        _ => return None,
    };
    let loses_it = |kind: PatternType, pattern: &str| {
        let prefixes = ["", namespace, namespace.trim_start_matches(':')];
        prefixes.iter().any(|prefix| {
            finds(kind, pattern, &format!("{prefix}{old}"))
                != finds(kind, pattern, &format!("{prefix}{new_name}"))
        })
    };
    let mut flow = None;
    program.files.iter().enumerate().find_map(|(index, file)| {
        file.statements.iter().find_map(|statement| {
            let (word, ..) = patterns_of(file, statement)
                .into_iter()
                .find(|(_, kind, pattern)| loses_it(*kind, pattern))?;
            let argv = &statement.command.argv;
            let compares_a_value = (1..argv.len()).any(|index| {
                index != word
                    && argv[index].kind != TokenType::Str
                    && is_dynamic_word(&statement.command.texts[index])
            });
            if !compares_a_value {
                return None;
            }
            let span = argv[word].span;
            flow.get_or_insert_with(|| Flow::of(program))
                .is_compared_with_names(index, span.start())
                .then(|| Finding {
                    file: index,
                    span: Some(span),
                    reason: PATTERN.to_owned(),
                })
        })
    })
}
