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

//! Procedures, namespaces, and variables that belong to no class.

use tcl_compiler::analyser::{Scope, ScopeKind, VarDef};
use tcl_compiler::naming::is_dynamic_word;
use tcl_lexer::{Span, TokenType};
use tcl_registry::{ArgRole, Traits};
use tcl_syntax::naming::{key_tail, qualify};

use super::Finding;
use super::leftovers::{NAMES, Place, Scan, Verdict, arguments};
use super::new_name::in_files;
use super::program::{File, Kind, Program, Statement, Target};
use crate::definition::namespace_context_at;
use crate::member_sites::contains;

mod cells;
mod commands;
mod elsewhere;
mod ensembles;
mod lives;
mod paths;
mod patterns;

pub(super) use cells::{UsedFrame, edits_in_an_unknown_frame, variable_named};
pub(super) use commands::{
    command_in_the_way, edits_a_call_of_another, edits_another_definition, is_imported_as,
};
pub(super) use elsewhere::{
    edits_a_name_of_its_own, edits_an_uncertain_path, edits_in_an_unknown_namespace,
    edits_in_another_interpreter,
};
pub(super) use ensembles::{edits_a_call_of_an_ensemble, is_listed_beside_a_map};
pub(super) use lives::runs_at_another_time;
pub(super) use paths::PathEnd;
pub(super) use patterns::{PATTERN, compared_pattern_loses_it};

const FRAME: &str = "this script runs in a frame that is only known when the program runs";
const PASSED: &str = "a procedure gets this and can use variables of its caller";
const ENSEMBLE: &str = "the ensemble finds the command under this word";

const VARIABLE_ROLES: [ArgRole; 4] = [
    ArgRole::VarWrite,
    ArgRole::VarRead,
    ArgRole::VarCell,
    ArgRole::LoopVarList,
];

/// A variable of no class.
pub(super) enum Cell {
    /// A local variable: the file and the body of its procedure.
    Local { uri: String, body: Span },
    /// A variable of a namespace, `::name` for a global one.
    Shared(String),
}

/// What the edits rename when no definition of a class, a method or a
/// procedure is among them.
pub(super) fn target(files: &[File<'_>]) -> Option<Target> {
    files
        .iter()
        .find_map(namespace_target)
        .or_else(|| cell_target(files))
        .or_else(|| files.iter().find_map(looped_target))
}

/// A procedure whose name is a word of the list that a loop reads.
fn looped_target(file: &File<'_>) -> Option<Target> {
    let procedures = &file.document.analysis.all_procs;
    let by_path = file.edits.iter().find_map(|edit| {
        // The edit can leave out the namespace: `a::name`.
        let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | ':');
        let before = &file.document.source[..edit.start() as usize];
        let start = u32::try_from(before.trim_end_matches(is_part).len()).ok()?;
        let path = file.text(Span::new(start, edit.end()));
        file.command_named(path, edit.start(), |name| procedures.contains_key(name))
    });
    let by_name = || {
        file.edits.iter().find_map(|edit| {
            let name = file.edited_name(*edit);
            let mut known = procedures.keys().filter(|key| key_tail(key) == name);
            known.next().filter(|_| known.next().is_none()).cloned()
        })
    };
    let command = by_path.or_else(by_name)?;
    Some(Target {
        name: key_tail(&command).to_owned(),
        kind: Kind::Procedure(command),
    })
}

fn namespace_target(file: &File<'_>) -> Option<Target> {
    let analysis = file.document.analysis;
    file.edits.iter().find_map(|edit| {
        let word = analysis
            .namespace_refs
            .iter()
            .find(|word| word.span.start() <= edit.start() && edit.end() <= word.span.end())?;
        let below = file
            .text(Span::new(edit.end(), word.span.end()))
            .trim_end_matches(['}', '"']);
        let namespace = word.qualified_name.strip_suffix(below)?;
        Some(Target {
            name: key_tail(namespace).to_owned(),
            kind: Kind::Namespace(namespace.to_owned()),
        })
    })
}

/// The name that an edited word writes, without an array index.
fn written_variable(file: &File<'_>, edit: Span) -> String {
    let name = file.edited_name(edit);
    let array = name
        .split_once('(')
        .map_or(name.as_str(), |(array, _)| array);
    key_tail(array).to_owned()
}

fn cell_target(files: &[File<'_>]) -> Option<Target> {
    let among = |pick: &dyn Fn(&File<'_>, &Scope, &VarDef, Span) -> Option<Cell>| {
        files.iter().find_map(|file| {
            file.edits.iter().find_map(|edit| {
                find_in_scopes(&file.document.analysis.global_scope, 0, &mut |scope| {
                    scope.variables.values().find_map(|variable| {
                        Some(Target {
                            kind: Kind::Cell(pick(file, scope, variable, *edit)?),
                            name: key_tail(&variable.name).to_owned(),
                        })
                    })
                })
            })
        })
    };
    let is_its_name = |file: &File<'_>, variable: &VarDef, edit: Span| {
        overlap(variable.definition_span, edit)
            && key_tail(&variable.name) == written_variable(file, edit)
    };
    let linked = || {
        among(&|file, _, variable, edit| {
            let cell = variable.link_target.as_ref()?;
            let is_edited = is_its_name(file, variable, edit)
                || variable
                    .link_target_span
                    .is_some_and(|span| overlap(span, edit));
            (is_edited && key_tail(cell) == written_variable(file, edit))
                .then(|| Cell::Shared(cell.clone()))
        })
        .map(|target| match &target.kind {
            // The link can have a name of its own.
            Kind::Cell(Cell::Shared(cell)) => Target {
                name: key_tail(cell).to_owned(),
                ..target
            },
            _ => target,
        })
    };
    let qualified = || {
        files.iter().find_map(|file| {
            let word = file
                .document
                .analysis
                .qualified_var_refs
                .iter()
                .find(|word| {
                    file.edits.iter().any(|edit| {
                        overlap(word.span, *edit)
                            && key_tail(&word.qualified_name) == written_variable(file, *edit)
                    })
                })?;
            Some(Target {
                name: key_tail(&word.qualified_name).to_owned(),
                kind: Kind::Cell(Cell::Shared(word.qualified_name.clone())),
            })
        })
    };
    let shared = || {
        among(&|file, scope, variable, edit| {
            (local_body(scope).is_none() && is_its_name(file, variable, edit))
                .then(|| Cell::Shared(cell_of(file, scope, &variable.name)))
        })
    };
    let local = |file: &File<'_>, scope: &Scope| {
        Some(Cell::Local {
            uri: file.uri.to_owned(),
            body: scope.body_span?,
        })
    };
    linked()
        .or_else(qualified)
        .or_else(shared)
        .or_else(|| {
            among(&|file, scope, variable, edit| {
                is_its_name(file, variable, edit)
                    .then(|| local(file, scope))
                    .flatten()
            })
        })
        // A variable that `dict with` makes at a word that is not its name.
        .or_else(|| {
            among(&|file, scope, variable, edit| {
                if !covers(edit, variable.definition_span) {
                    None
                } else if local_body(scope).is_some() {
                    local(file, scope)
                } else {
                    Some(Cell::Shared(cell_of(file, scope, &variable.name)))
                }
            })
        })
}

fn overlap(a: Span, b: Span) -> bool {
    a.start() < b.end() && b.start() < a.end()
}

fn covers(edit: Span, span: Span) -> bool {
    edit.start() <= span.start() && span.end() <= edit.end()
}

/// Whether `edit` covers the word that declares some variable.
fn is_declaration(global: &Scope, edit: Span) -> bool {
    find_in_scopes(global, 0, &mut |scope| {
        let mut variables = scope.variables.values();
        variables
            .any(|variable| covers(edit, variable.definition_span))
            .then_some(())
    })
    .is_some()
}

/// The body of the procedure whose variables `scope` holds.
fn local_body(scope: &Scope) -> Option<Span> {
    scope
        .body_span
        .filter(|_| matches!(scope.kind, ScopeKind::Proc | ScopeKind::Method))
}

/// The first answer of `find`, from the inner scopes outwards.
fn find_in_scopes<T>(
    scope: &Scope,
    depth: u32,
    find: &mut impl FnMut(&Scope) -> Option<T>,
) -> Option<T> {
    if crate::MAX_SCOPE_WALK_DEPTH.exceeded(depth) {
        return None;
    }
    for child in &scope.children {
        if let Some(found) = find_in_scopes(child, depth + 1, find) {
            return Some(found);
        }
    }
    find(scope)
}

/// The qualified name of the variable that `scope` holds as `name`.
fn cell_of(file: &File<'_>, scope: &Scope, name: &str) -> String {
    let namespace = match (scope.kind, scope.body_span) {
        (ScopeKind::Namespace, Some(body)) => {
            namespace_context_at(&file.document.analysis.global_scope, body.start(), &[])
        }
        _ => "::".to_owned(),
    };
    qualify(&namespace, name)
}

/// The innermost scope around `offset`.
fn scope_at(scope: &Scope, offset: u32, depth: u32) -> &Scope {
    if crate::MAX_SCOPE_WALK_DEPTH.exceeded(depth) {
        return scope;
    }
    scope
        .children
        .iter()
        .filter(|child| child.body_span.is_some_and(|body| contains(body, offset)))
        .min_by_key(|child| child.body_span.map(|body| body.end() - body.start()))
        .map_or(scope, |child| scope_at(child, offset, depth + 1))
}

fn holder(cell: &str) -> &str {
    match cell.rfind("::") {
        Some(0) | None => "::",
        Some(at) => &cell[..at],
    }
}

pub(super) fn traits_of(file: &File<'_>, statement: &Statement) -> Traits {
    file.document.registry.invocation_traits(
        statement.command.name(),
        &arguments(statement),
        Some(file.document.dialect.surface_query()),
    )
}

/// The first word of `upvar` or `uplevel`, if it names a level.
pub(super) fn level(statement: &Statement) -> Option<&str> {
    let word = statement.command.texts.get(1)?;
    let digits = word.strip_prefix('#').unwrap_or(word);
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(word)
}

/// An edited word that does not write the variable's name: `dict with d {…}`
/// makes a variable for each key, and the word that defines them is `d`.
pub(super) fn edits_another_name(program: &Program<'_>) -> Option<Finding> {
    let Kind::Cell(_) = program.target.kind else {
        return None;
    };
    in_files(program, |file| {
        let global = &file.document.analysis.global_scope;
        let written: Vec<String> = file
            .edits
            .iter()
            .map(|edit| written_variable(file, *edit))
            .collect();
        let mut edited = file.edits.iter().zip(&written);
        edited
            .find(|(edit, name)| {
                let mut names_it = false;
                let mut declares_another = false;
                find_in_scopes(global, 0, &mut |scope| -> Option<()> {
                    for variable in scope.variables.values() {
                        let variable_name = key_tail(&variable.name);
                        let is_declared = covers(**edit, variable.definition_span);
                        if variable_name == name.as_str() {
                            let mut uses = variable.references.iter();
                            names_it |= is_declared || uses.any(|span| overlap(*span, **edit));
                        } else if is_declared {
                            declares_another |= written.iter().any(|name| name == variable_name);
                        }
                    }
                    None
                });
                declares_another
                    || !names_it && is_declaration(global, **edit)
                    || is_a_second_name(file, **edit, name, &program.target.name)
            })
            .map(|(edit, _)| *edit)
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: "the variable gets its name from the value that is used here".to_owned(),
    })
}

/// Whether the edit changes `w` of `upvar #0 v w`, which is `v` itself in the
/// global scope.
fn is_a_second_name(file: &File<'_>, edit: Span, written: &str, name: &str) -> bool {
    written != name
        && file
            .statement_at(edit.start())
            .is_some_and(|(statement, word)| {
                word > 0 && traits_of(file, statement).contains(Traits::ALIASES_CALLER_FRAME)
            })
}

/// A variable of a namespace that is the global one of the same name while the
/// namespace has none: Tcl 8 looks there too.
pub(super) fn is_the_global_one(program: &Program<'_>) -> Option<Finding> {
    let Kind::Cell(Cell::Shared(cell)) = &program.target.kind else {
        return None;
    };
    let name = &program.target.name;
    if holder(cell) == "::" {
        return None;
    }
    // `variable name` in the namespace makes the variable first.
    let can_miss = |file: &File<'_>| {
        let declares = |edit: &Span| {
            file.statement_at(edit.start())
                .is_some_and(|(statement, _)| {
                    let (head, args) = (statement.command.name(), &statement.command.texts[1..]);
                    tcl_compiler::var_scoping::is_scope_alias_call(
                        file.document.registry,
                        head,
                        args,
                    )
                })
        };
        let global = &file.document.analysis.global_scope;
        let in_namespace =
            |edit: &&Span| scope_at(global, edit.start(), 0).kind == ScopeKind::Namespace;
        let mut edits: Vec<Span> = file.edits.iter().filter(in_namespace).copied().collect();
        edits.sort_by_key(|edit| edit.start());
        edits.first().is_some_and(|edit| !declares(edit))
    };
    if !program.files.iter().any(can_miss) {
        return None;
    }
    in_files(program, |file| {
        let analysis = file.document.analysis;
        if !analysis.ns_var_global_fallback() {
            return None;
        }
        let global = format!("::{name}");
        find_in_scopes(&analysis.global_scope, 0, &mut |scope| {
            let variable = scope.variables.get(name)?;
            let is_global = match &variable.link_target {
                Some(cell) => *cell == global,
                None => {
                    matches!(scope.kind, ScopeKind::Global | ScopeKind::Uplevel)
                        && !file.is_edited(variable.definition_span)
                }
            };
            is_global.then_some(variable.definition_span)
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: "Tcl 8 can use this global variable instead of the namespace's".to_owned(),
    })
}

/// A pattern of `info vars` or `info procs` that finds the old name only.
pub(super) fn pattern_loses_it(program: &Program<'_>, new_name: &str) -> Option<Finding> {
    let (qualified, trait_of_kind) = match &program.target.kind {
        Kind::Procedure(command) => (command, Traits::REFLECTS_COMMAND_NAMES),
        Kind::Cell(Cell::Shared(cell)) => (cell, Traits::INTROSPECTS_BY_NAME),
        _ => return None,
    };
    let renamed = format!(
        "{}{new_name}",
        qualified.strip_suffix(program.target.name.as_str())?
    );
    in_files(program, |file| {
        file.statements.iter().find_map(|statement| {
            let pattern = statement.command.texts.get(2)?;
            let is_export = file
                .document
                .analysis
                .namespace_exports
                .iter()
                .any(|export| overlap(export.range, statement.command.argv[2].span));
            if is_export && !imports_by_pattern(program, qualified)
                || !pattern.contains(['*', '?', '['])
                || statement.command.argv[2].kind == TokenType::Var
                || is_dynamic_word(pattern) && statement.command.argv[2].kind != TokenType::Str
                || !traits_of(file, statement).contains(trait_of_kind)
            {
                return None;
            }
            let at = statement.command.span.start();
            let analysis = file.document.analysis;
            let here =
                namespace_context_at(&analysis.global_scope, at, &analysis.namespace_overrides);
            let pattern = qualify(&here, pattern);
            let finds = |name: &str| tcl_syntax::glob::string_match(&pattern, name);
            (finds(qualified) != finds(&renamed)).then_some(statement.command.argv[2].span)
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: PATTERN.to_owned(),
    })
}

/// Whether the program imports the command by a pattern, which finds only what
/// is exported. For the calls of an ensemble, the rename itself has checked
/// the exports.
fn imports_by_pattern(program: &Program<'_>, qualified: &str) -> bool {
    program
        .files
        .iter()
        .flat_map(|file| &file.document.analysis.namespace_imports)
        .any(|import| {
            let pattern = qualify("::", &import.pattern);
            pattern.contains(['*', '?', '[']) && tcl_syntax::glob::string_match(&pattern, qualified)
        })
}

impl Scan<'_, '_> {
    /// Whether the statement gives names of the renamed kind, as `info procs`
    /// does.
    pub(super) fn lists_names(&self, statement: &Statement) -> bool {
        let traits = traits_of(self.file, statement);
        let reflects = traits.contains(Traits::REFLECTS_COMMAND_NAMES);
        match &self.program.target.kind {
            Kind::Procedure(_) => reflects,
            Kind::Cell(cell @ Cell::Local { .. }) if self.lists_the_parameters(cell, statement) => {
                true
            }
            Kind::Cell(_) => traits.contains(Traits::INTROSPECTS_BY_NAME) && !reflects,
            Kind::Namespace(_) => {
                let spec = self.file.document.registry.get(statement.command.name());
                reflects
                    || spec.is_some_and(|spec| {
                        let mut parts = spec.subcommands.iter();
                        parts.any(|part| part.traits.contains(Traits::DECLARES_NAMESPACE))
                    })
            }
            _ => false,
        }
    }

    /// The path (`a::b`) that ends with the place's word, and where it starts.
    pub(super) fn path_of(&self, place: &Place<'_>) -> (u32, &str) {
        let before = self.before(place);
        let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | ':');
        let start = before.trim_end_matches(is_part).len();
        let end = place.span.end() as usize;
        (
            u32::try_from(start).unwrap_or(place.span.start()),
            &self.file.document.source[start..end],
        )
    }

    /// Whether the path at the place continues a computed part: `${ns}::name`.
    fn follows_a_computed_part(&self, place: &Place<'_>) -> bool {
        let (start, path) = self.path_of(place);
        path.starts_with("::")
            && self.file.document.source[..start as usize].ends_with(['}', ']', ')'])
    }

    fn namespace_at(&self, offset: u32) -> String {
        let analysis = self.file.document.analysis;
        namespace_context_at(
            &analysis.global_scope,
            offset,
            &analysis.namespace_overrides,
        )
    }

    /// The program's procedure that `word` calls at `offset`.
    fn called_procedure(&self, word: &str, offset: u32) -> Option<String> {
        self.file.command_named(word, offset, |name| {
            self.program
                .files
                .iter()
                .any(|file| file.document.analysis.all_procs.contains_key(name))
        })
    }

    /// Whether the place is a pattern in the clause list of a `switch`: the
    /// scripts there have statements of their own.
    fn is_case_pattern(&self, place: &Place<'_>) -> bool {
        self.file
            .document
            .registry
            .case_invocation(
                place.statement.command.name(),
                &arguments(place.statement),
                Some(self.file.document.dialect.surface_query()),
            )
            .and_then(|(_, invocation)| invocation.clause_list_index)
            .is_some_and(|list| list + 1 == place.index)
    }

    /// Whether the place's word is a whole script that a command such as
    /// `eval` runs.
    fn is_script(place: &Place<'_>) -> bool {
        place.statement.command.argv.len() == 1
            && Self::word(place.statement, 0).contains(char::is_whitespace)
    }

    /// Whether a script that is read from a text can have a command at
    /// `start`.
    fn can_start_a_command(&self, start: u32) -> bool {
        let before = &self.file.document.source[..start as usize];
        let line = before.trim_end_matches([' ', '\t']);
        line.ends_with(['{', '"', '[', ';', '\n']) || line.is_empty()
    }

    fn names_variable(&self, place: &Place<'_>) -> Verdict {
        let roles = [ArgRole::VarWrite, ArgRole::VarRead, ArgRole::VarCell];
        if self.has_role(place.statement, place.index, &roles) {
            Verdict::Used(NAMES)
        } else {
            Verdict::Harmless
        }
    }
}
