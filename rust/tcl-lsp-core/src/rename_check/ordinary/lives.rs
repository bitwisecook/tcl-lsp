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

//! A name that stands for several commands in turn: `rename` moves a procedure
//! away and `proc` makes a new one, or an alias takes the name over.

use super::{overlap, scope_at};
use crate::references::another_command_at;
use crate::rename_check::leftovers::{Place, Scan};
use crate::rename_check::new_name::in_files;
use crate::rename_check::program::{File, Kind, Program, Statement};
use crate::rename_check::{Finding, has_word};
use tcl_compiler::alias::created_command_names;
use tcl_compiler::analyser::{ProcDef, ScopeKind};
use tcl_compiler::naming::is_dynamic_word;
use tcl_lexer::{Span, TokenType};
use tcl_registry::Traits;

/// The file and the declaration that the rename changes.
fn declaration<'p, 'a>(
    program: &'p Program<'a>,
    command: &str,
) -> Option<(&'p File<'a>, &'a ProcDef)> {
    program.files.iter().find_map(|file| {
        let mut known = file.document.analysis.proc_declarations(command);
        known
            .rfind(|def| file.is_edited(def.name_span))
            .map(|def| (file, def))
    })
}

pub(super) fn is_in_a_body(file: &File<'_>, offset: u32) -> bool {
    let analysis = file.document.analysis;
    analysis.offset_is_inside_any_definition_body(offset)
}

/// Whether the file runs the code at `offset` once, where it stands: only
/// `namespace eval` is around it.
pub(super) fn runs_in_order(file: &File<'_>, offset: u32) -> bool {
    let analysis = file.document.analysis;
    let scope = scope_at(&analysis.global_scope, offset, 0);
    let namespace = scope
        .body_span
        .filter(|_| matches!(scope.kind, ScopeKind::Namespace));
    file.statements.iter().all(|statement| {
        let mut words = statement.command.argv.iter().skip(1);
        words.all(|word| {
            word.kind != TokenType::Str
                || !(word.span.start() < offset && offset < word.span.end())
                || namespace.is_some_and(|body| overlap(body, word.span))
                    && word.span.start() <= namespace.map_or(0, Span::start)
        })
    })
}

/// Whether a command between `from` and `to` of the file `home`, outside of
/// bodies, can run the procedure around `offset` of `file`.
fn can_run_between(
    program: &Program<'_>,
    home: &File<'_>,
    (from, to): (u32, u32),
    file: &File<'_>,
    offset: u32,
) -> bool {
    let analysis = file.document.analysis;
    let around = analysis
        .all_procs
        .values()
        .filter(|def| def.body_span.start() <= offset && offset < def.body_span.end())
        .min_by_key(|def| def.body_span.end() - def.body_span.start());
    if around.is_none() && is_in_a_body(file, offset) {
        return true;
    }
    let Program { files, target, .. } = program;
    let Kind::Procedure(command) = &target.kind else {
        return true;
    };
    let declares = |statement: &Statement| {
        let name = statement.command.argv.get(1).map(|word| word.span);
        let mut sites = home.document.analysis.proc_declaration_sites.iter();
        name.is_some_and(|name| sites.any(|(_, site)| overlap(*site, name)))
    };
    let runs_it = |statement: &Statement| {
        let head = statement.command.name();
        let at = statement.command.span.start();
        let registry = home.document.registry;
        let loads = registry.get(head).is_some_and(|spec| {
            spec.traits
                .intersects(Traits::SOURCES_FILE.union(Traits::DYNAMIC_EVAL_BODY))
        });
        let calls_another = || {
            home.command_named(head, at, |name| {
                files
                    .iter()
                    .any(|file| file.document.analysis.all_procs.contains_key(name))
            })
            .is_some_and(|name| name != *command)
        };
        let names_it =
            || around.is_some_and(|def| has_word(home.text(statement.command.span), &def.name));
        loads || is_dynamic_word(head) || calls_another() || names_it()
    };
    let requires = |file: &File<'_>| {
        let mut requires = file.document.analysis.package_requires.iter();
        requires.any(|require| (from..to).contains(&require.range.start()))
    };
    // The procedures of the name itself run there.
    let named_by_them = || {
        let mut known = home.document.analysis.proc_declarations(command);
        around.is_some_and(|def| known.any(|own| has_word(home.text(own.body_span), &def.name)))
    };
    requires(home)
        || named_by_them()
        || home
            .statements
            .iter()
            .filter(|statement| (from..to).contains(&statement.command.span.start()))
            .filter(|statement| !is_in_a_body(home, statement.command.span.start()))
            .filter(|statement| !declares(statement))
            .any(runs_it)
}

/// A use of the renamed procedure that can run while its name stands for
/// another command.
pub(in crate::rename_check) fn runs_at_another_time(program: &Program<'_>) -> Option<Finding> {
    let Kind::Procedure(command) = &program.target.kind else {
        return None;
    };
    let (home, def) = declaration(program, command)?;
    let declared = def.name_span.start();
    let known = home.document.analysis.proc_declarations(command);
    let replaced = another_command_at(home.document.analysis, def, u32::MAX).is_some();
    let first = known
        .map(|def| def.name_span.start())
        .find(|at| another_command_at(home.document.analysis, def, *at).is_some());
    if first.is_none() && !replaced {
        return None;
    }
    in_files(program, |file| {
        file.edits.iter().copied().find(|edit| {
            let at = edit.start();
            let is_here = file.uri == home.uri;
            if is_here && !is_in_a_body(file, at) {
                !runs_in_order(file, at)
            } else {
                // Bodies run last.
                replaced
                    || first.is_some_and(|first| {
                        can_run_between(program, home, (first, declared), file, at)
                    })
            }
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: "this can run while the name stands for another command".to_owned(),
    })
}

impl Scan<'_, '_> {
    /// Whether the place names a command that has the name before or after the
    /// renamed procedure.
    pub(super) fn is_another_command(&self, command: &str, place: &Place<'_>, path: &str) -> bool {
        let Some((home, def)) = declaration(self.program, command) else {
            return false;
        };
        let word = Self::word(place.statement, place.index);
        if word != path {
            return false;
        }
        let analysis = home.document.analysis;
        let is_here = self.file.uri == home.uri;
        let offset = place.span.start();
        let in_order = is_here && !is_in_a_body(home, offset);
        let at = if is_here { offset } else { u32::MAX };
        let Some(since) = another_command_at(analysis, def, at) else {
            return in_order && self.takes_the_name_over(command, def, place);
        };
        let is_name = place.index == 0
            || self.looks_up_commands(place)
            || self.takes_the_name_over(command, def, place)
            || analysis
                .proc_declaration_sites
                .iter()
                .any(|(_, site)| is_here && overlap(*site, place.span));
        let declared = def.name_span.start();
        is_name
            && if in_order {
                runs_in_order(home, offset)
            } else {
                !can_run_between(
                    self.program,
                    home,
                    (declared, since.max(declared)),
                    self.file,
                    offset,
                )
            }
    }

    /// Whether the word is the name of an alias that replaces the procedure.
    fn takes_the_name_over(&self, command: &str, def: &ProcDef, place: &Place<'_>) -> bool {
        let statement = &place.statement.command;
        let end = statement.span.end();
        let word = Self::word(place.statement, place.index);
        let (head, args) = (statement.name(), &statement.texts[1..]);
        let analysis = self.file.document.analysis;
        analysis.command_aliases.contains_key(command)
            && runs_in_order(self.file, place.span.start())
            && args.iter().filter(|arg| *arg == word).count() == 1
            && created_command_names(self.file.document.registry, head, args)
                .iter()
                .any(|name| name == word)
            && another_command_at(analysis, def, end).is_some()
    }
}
