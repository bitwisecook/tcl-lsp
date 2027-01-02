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

//! Variables: names that are taken, and places that keep the old name.

use super::{
    Cell, FRAME, PASSED, VARIABLE_ROLES, cell_of, find_in_scopes, holder, level, local_body,
    overlap, scope_at, traits_of,
};
use crate::definition::namespace_context_at;
use crate::member_sites::contains;
use crate::rename_check::Finding;
use crate::rename_check::leftovers::{Place, RUN, Scan, VARIABLE, Verdict, arguments};
use crate::rename_check::new_name::{Taken, in_files};
use crate::rename_check::program::{Kind, Program, Statement};
use tcl_compiler::analyser::{ScopeKind, VarDef};
use tcl_compiler::naming::is_dynamic_word;
use tcl_compiler::var_scoping::is_scope_alias_call;
use tcl_lexer::{Span, TokenType};
use tcl_registry::{ArgRole, Traits};
use tcl_syntax::naming::{key_tail, qualify};

/// A variable that already has the new name where the old one is used.
pub(in crate::rename_check) fn variable_named(
    program: &Program<'_>,
    cell: &Cell,
    new_name: &str,
) -> Option<Taken> {
    let taken = |(file, span): (usize, Span)| (file, Some(span), "a variable".to_owned());
    let new_cell = match cell {
        Cell::Local { .. } => None,
        Cell::Shared(cell) => Some(qualify(holder(cell), new_name)),
    };
    in_files(program, |file| {
        let analysis = file.document.analysis;
        let in_scope = find_in_scopes(&analysis.global_scope, 0, &mut |scope| {
            let other = scope.variables.get(new_name);
            match cell {
                Cell::Local { uri, body } => other
                    .filter(|_| file.uri == uri && scope.body_span == Some(*body))
                    .map(|variable| variable.definition_span),
                Cell::Shared(cell) => {
                    let links = scope
                        .variables
                        .get(&program.target.name)
                        .is_some_and(|old| {
                            old.link_target.as_ref() == Some(cell)
                                && file.is_edited(old.definition_span)
                        });
                    let holds = matches!(scope.kind, ScopeKind::Global | ScopeKind::Namespace)
                        && cell_of(file, scope, &program.target.name) == *cell;
                    other
                        .filter(|_| links || holds)
                        .map(|variable| variable.definition_span)
                }
            }
        });
        in_scope.or_else(|| {
            analysis
                .qualified_var_refs
                .iter()
                .find(|word| Some(&word.qualified_name) == new_cell.as_ref())
                .map(|word| word.span)
        })
    })
    .map(taken)
}

/// How the variables at a place relate to the renamed one.
#[derive(PartialEq, Eq)]
enum Frame {
    Same,
    Other,
    /// `uplevel $n {…}`.
    Unknown,
}

/// Whose variables a statement can use by a name that it takes from a value.
#[derive(PartialEq, Eq)]
pub(in crate::rename_check) enum UsedFrame {
    /// Those of the frame that has the renamed one.
    Own,
    /// Those of a caller, as `upvar 1 $name` does.
    Caller,
    Other,
}

impl Scan<'_, '_> {
    pub(in crate::rename_check) fn cell_verdict(&self, cell: &Cell, place: &Place<'_>) -> Verdict {
        if self.is_in_a_definition_without_reading(place) {
            return Verdict::Harmless;
        }
        if self.is_case_pattern(place) {
            return self.case_verdict(place);
        }
        let (start, path) = self.path_of(place);
        let offset = place.span.start();
        // `-name` is an option or a key.
        if self.file.document.source[..start as usize].ends_with('-') {
            return Verdict::Harmless;
        }
        if path.contains("::") {
            return self.qualified_verdict(cell, place, path);
        }
        if self.links_the_cell(cell, place) || self.links_an_unknown_cell(cell, place) {
            return Verdict::Used(VARIABLE);
        }
        if self.file.document.source[place.span.end() as usize..].starts_with("::")
            || place.index == 0 && !Self::is_script(place)
            || self.is_a_call(place, start, path)
            || self.in_lambda(offset)
                && !matches!(cell, Cell::Local { body, .. } if self.in_lambda(body.start()))
        {
            return Verdict::Harmless;
        }
        if self.names_the_parameter(cell, place.statement, place.index) && place.whole {
            return Verdict::Used(VARIABLE);
        }
        let traits = traits_of(self.file, place.statement);
        if traits.contains(Traits::ALIASES_CALLER_FRAME) {
            return self.upvar_verdict(cell, place);
        }
        match self.frame(cell, offset) {
            Frame::Same => {}
            Frame::Other if self.is_a_text_for_the_frame(place) => {
                return match cell {
                    Cell::Shared(_) => Verdict::Text,
                    Cell::Local { .. } => match self.verdict_on_a_parameter(cell, place) {
                        Verdict::Harmless => Verdict::TextForTheFrame,
                        verdict => verdict,
                    },
                };
            }
            Frame::Other if matches!(cell, Cell::Shared(_)) => {
                return if self.is_a_text_for_elsewhere(place) {
                    Verdict::Text
                } else {
                    Verdict::Harmless
                };
            }
            Frame::Other => return self.verdict_on_a_parameter(cell, place),
            Frame::Unknown => return Verdict::Used(FRAME),
        }
        if place.index == 0 {
            return Verdict::Used(RUN);
        }
        let is_text = place.statement.command.argv[place.index].kind == TokenType::Str
            && !self.has_role(place.statement, place.index, &[ArgRole::Expr]);
        let is_reference = self.is_variable_reference(place)
            || self.file.document.source[..start as usize].ends_with('$');
        if is_reference && !is_text
            || self.has_role(place.statement, place.index, &VARIABLE_ROLES)
                && self.is_name_word(place)
            // `trace info variable name`.
            || self.is_array_or_name(place)
                && place.index > 2
                && traits.contains(Traits::TARGETS_VARIABLE_BY_NAME)
            || place.whole
                && place.index > 1
                && traits.contains(Traits::INTROSPECTS_BY_NAME)
                && !traits.contains(Traits::REFLECTS_COMMAND_NAMES)
        {
            return Verdict::Used(VARIABLE);
        }
        if place.index > 0
            && let Some(called) = self.called_procedure(place.statement.command.name(), offset)
        {
            return if self.reaches_its_caller(&called, cell) {
                Verdict::Used(PASSED)
            } else {
                self.text_verdict(place)
            };
        }
        if place.whole && place.index > 0 && self.has_a_computed_head(place.statement) {
            return Verdict::Used(PASSED);
        }
        if self.is_a_default_value(place) || is_reference && self.stays_a_text(place) {
            return Verdict::Text;
        }
        self.text_verdict(place)
    }

    /// Whether the place stands in a definition statement of a class that
    /// doesn't use a variable there. `if {$::f} {…}` and `superclass $::c` do.
    fn is_in_a_definition_without_reading(&self, place: &Place<'_>) -> bool {
        let Some(definition) = &place.statement.definition else {
            return false;
        };
        let is_reference = self.is_variable_reference(place);
        if definition.member.is_some() {
            return !is_reference
                || place.statement.command.argv[place.index].kind == TokenType::Str;
        }
        !is_reference
            && !self.has_role(place.statement, place.index, &[ArgRole::Expr])
            && !self.has_role(place.statement, place.index, &VARIABLE_ROLES)
    }

    /// Whether the place stands in a text of another frame, and the program
    /// runs texts or takes names from values: `eval $script`, `global $name`.
    fn is_a_text_for_the_frame(&self, place: &Place<'_>) -> bool {
        !self.is_replaced_by_its_value(place)
            && (self.is_a_default_value(place) || matches!(self.text_verdict(place), Verdict::Text))
    }

    /// Whether the place is a `$name` that Tcl replaces before the command runs.
    pub(super) fn is_replaced_by_its_value(&self, place: &Place<'_>) -> bool {
        let start = self.path_of(place).0 as usize;
        let before = &self.file.document.source[..start];
        place.statement.command.argv[place.index].kind != TokenType::Str
            && (before.ends_with('$') || before.ends_with("${"))
    }

    /// In which frame the statement runs a value or takes a name from it.
    pub(in crate::rename_check) fn used_frame(&self, statement: &Statement) -> UsedFrame {
        let is_alias = traits_of(self.file, statement).contains(Traits::ALIASES_CALLER_FRAME);
        if is_alias && level(statement) != Some("0") || self.shifts_the_frame(statement) {
            return UsedFrame::Caller;
        }
        if self.can_see_the_cell(statement) {
            UsedFrame::Own
        } else {
            UsedFrame::Other
        }
    }

    /// Whether the statement can run in the frame of the renamed variable.
    pub(in crate::rename_check) fn can_see_the_cell(&self, statement: &Statement) -> bool {
        let offset = statement.command.span.start();
        matches!(&self.program.target.kind, Kind::Cell(cell) if self.frame(cell, offset) != Frame::Other)
    }

    /// The words of `upvar` that name variables of its own frame.
    pub(in crate::rename_check) fn local_names(
        statement: &Statement,
    ) -> impl Iterator<Item = usize> {
        let first = 1 + usize::from(level(statement).is_some());
        (first + 1..statement.command.texts.len()).step_by(2)
    }

    /// Whether it runs a script in the frame of a caller.
    pub(in crate::rename_check) fn shifts_the_frame(&self, statement: &Statement) -> bool {
        traits_of(self.file, statement).contains(Traits::EVALUATES_IN_SHIFTED_FRAME)
            && level(statement) != Some("0")
    }

    /// Whether the place stands in the default value of a parameter.
    fn is_a_default_value(&self, place: &Place<'_>) -> bool {
        self.has_role(place.statement, place.index, &[ArgRole::ParamList])
            && !self.is_parameter_name(place)
    }

    /// Whether `$name` stands in the text of a `subst` that leaves it as it
    /// is: behind a backslash, or because variables are not substituted.
    fn stays_a_text(&self, place: &Place<'_>) -> bool {
        let args = arguments(place.statement);
        let registry = self.file.document.registry;
        let head = place.statement.command.name();
        let Some(kinds) = registry.substitutions_performed(head, &args) else {
            return false;
        };
        let before = self.before(place).trim_end_matches('{');
        let before = before.strip_suffix('$').unwrap_or(before);
        let backslashes = before.len() - before.trim_end_matches('\\').len();
        // Code in the text has statements of its own.
        place.index == args.len() && (!kinds.variables || backslashes % 2 == 1 && kinds.backslashes)
    }

    /// Whether a command that is only known when the program runs gets the
    /// words of `statement`.
    pub(in crate::rename_check) fn has_a_computed_head(&self, statement: &Statement) -> bool {
        matches!(
            statement.command.argv[0].kind,
            TokenType::Var | TokenType::Cmd
        ) && self.receiver(statement).is_none()
    }

    /// Whether the word is a command in a text that runs, not a variable.
    fn is_a_call(&self, place: &Place<'_>, start: u32, path: &str) -> bool {
        if self.has_role(place.statement, place.index, &[ArgRole::CommandPrefix]) {
            return place.whole;
        }
        let command = place.statement.command.name();
        !place.whole
            && self.can_start_a_command(start)
            && self.called_procedure(path, start).is_some()
            && (self.runs(place.statement, place.index)
                || self.called_procedure(command, start).is_some())
    }

    /// Whether the place names the variable in a link: `namespace upvar n v x`.
    fn links_the_cell(&self, cell: &Cell, place: &Place<'_>) -> bool {
        let Cell::Shared(cell) = cell else {
            return false;
        };
        let global = &self.file.document.analysis.global_scope;
        find_in_scopes(global, 0, &mut |scope| {
            scope.variables.values().find_map(|variable| {
                let span = variable.link_target_span?;
                (overlap(span, place.span) && variable.link_target.as_ref() == Some(cell))
                    .then_some(())
            })
        })
        .is_some()
    }

    /// Whether the statement links variables by name, as `global name` does.
    fn links_a_name(&self, statement: &Statement) -> bool {
        let command = &statement.command;
        let registry = self.file.document.registry;
        is_scope_alias_call(registry, command.name(), &command.texts[1..])
    }

    /// Whether the place names a variable of a computed namespace in a link.
    fn links_an_unknown_cell(&self, cell: &Cell, place: &Place<'_>) -> bool {
        matches!(cell, Cell::Shared(_)) && self.links_from_a_computed_namespace(place)
    }

    /// Whether the place is `v` in `namespace upvar $namespace v x`.
    pub(in crate::rename_check) fn links_from_a_computed_namespace(
        &self,
        place: &Place<'_>,
    ) -> bool {
        self.has_role(place.statement, place.index, &[ArgRole::VarCell])
            && (1..place.index).any(|index| {
                self.has_role(place.statement, index, &[ArgRole::NamespaceName])
                    && is_dynamic_word(Self::word(place.statement, index))
            })
    }

    /// Whether the word is the variable's name, with or without an index.
    fn is_name_word(&self, place: &Place<'_>) -> bool {
        let word = Self::word(place.statement, place.index);
        let name = word.split_once('(').map_or(word, |(array, _)| array);
        name.split_whitespace()
            .any(|name| name == self.program.target.name)
    }

    fn qualified_verdict(&self, cell: &Cell, place: &Place<'_>, path: &str) -> Verdict {
        let Cell::Shared(cell) = cell else {
            return Verdict::Harmless;
        };
        if self.follows_a_computed_part(place) {
            return if self.is_command_word(place) {
                Verdict::Harmless
            } else {
                Verdict::Used(VARIABLE)
            };
        }
        if self.has_role(place.statement, place.index, &[ArgRole::NamespaceName]) {
            return Verdict::Harmless;
        }
        let here = self.namespace_at(place.span.start());
        if qualify(&here, path) != *cell
            && qualify("::", path) != *cell
            && !self.finds_elsewhere(place.span.start(), path)
        {
            return Verdict::Harmless;
        }
        let is_reference = self.is_variable_reference(place)
            || self.file.document.source[..self.path_of(place).0 as usize].ends_with(['$', '{']);
        let is_printed = matches!(self.text_verdict(place), Verdict::Harmless);
        if self.is_command_word(place)
            || is_printed
                && !is_reference
                && matches!(self.names_variable(place), Verdict::Harmless)
        {
            return Verdict::Harmless;
        }
        Verdict::Used(VARIABLE)
    }

    /// Whether the word is the name alone, or an element of it: `a($k)`.
    fn is_array_or_name(&self, place: &Place<'_>) -> bool {
        let word = Self::word(place.statement, place.index);
        let rest = word.strip_prefix(self.program.target.name.as_str());
        place.whole || rest.is_some_and(|rest| rest.starts_with('('))
    }

    fn is_command_word(&self, place: &Place<'_>) -> bool {
        place.index == 0 && !self.is_variable_reference(place)
    }

    /// `upvar 1 name x` names a variable of a frame that calls this one.
    fn upvar_verdict(&self, cell: &Cell, place: &Place<'_>) -> Verdict {
        // `upvar $level name x`: names stand in pairs.
        let is_computed =
            level(place.statement).is_none() && place.statement.command.texts.len() % 2 == 0;
        let first = usize::from(is_computed || level(place.statement).is_some()) + 1;
        if !self.is_array_or_name(place) || place.index < first || (place.index - first) % 2 == 1 {
            return Verdict::Harmless;
        }
        let offset = place.span.start();
        let reaches = match level(place.statement) {
            None if is_computed => true,
            Some("0") => self.frame(cell, offset) != Frame::Other,
            Some("#0") => matches!(cell, Cell::Shared(cell) if holder(cell) == "::"),
            _ => self
                .procedure_around(offset)
                .is_none_or(|name| self.is_called_in_frame(cell, &name)),
        };
        if reaches {
            Verdict::Used(VARIABLE)
        } else {
            Verdict::Harmless
        }
    }

    fn procedure_around(&self, offset: u32) -> Option<String> {
        self.file
            .procedures()
            .filter(|procedure| contains(procedure.body_span, offset))
            .min_by_key(|procedure| procedure.body_span.end() - procedure.body_span.start())
            .map(|procedure| procedure.qualified_name.clone())
    }

    /// Whether the code that sees the variable calls the procedure `name`.
    fn is_called_in_frame(&self, cell: &Cell, name: &str) -> bool {
        self.program.files.iter().any(|file| {
            let scan = Scan {
                program: self.program,
                file,
            };
            file.statements.iter().any(|statement| {
                let offset = statement.command.span.start();
                key_tail(statement.command.name()) == key_tail(name)
                    && scan.frame(cell, offset) != Frame::Other
            })
        })
    }

    /// Whether the code at `offset` can use the renamed variable.
    pub(in crate::rename_check) fn can_see(&self, cell: &Cell, offset: u32) -> bool {
        self.frame(cell, offset) != Frame::Other
    }

    /// Whether the variables at `offset` are those that the renamed one is
    /// among.
    fn frame(&self, cell: &Cell, offset: u32) -> Frame {
        if self.in_unknown_frame(offset) {
            return Frame::Unknown;
        }
        let analysis = self.file.document.analysis;
        let scope = scope_at(&analysis.global_scope, offset, 0);
        let own: Option<&VarDef> = scope.variables.get(&self.program.target.name);
        let same = match cell {
            Cell::Local { uri, body } => self.file.uri == uri && scope.body_span == Some(*body),
            Cell::Shared(_)
                if self.is_in_an_unknown_namespace(offset)
                    && (local_body(scope).is_none_or(|body| {
                        self.enters_a_namespace_after(body.start(), offset)
                    }) || own.is_some_and(|own| own.link_target.is_some())) =>
            {
                return Frame::Unknown;
            }
            Cell::Shared(cell) => {
                let namespace = match (scope.kind, scope.body_span) {
                    (ScopeKind::Global | ScopeKind::Uplevel, _) => Some("::".to_owned()),
                    (ScopeKind::Namespace, Some(body)) => Some(namespace_context_at(
                        &analysis.global_scope,
                        body.start(),
                        &[],
                    )),
                    _ => None,
                };
                match namespace {
                    Some(namespace) => {
                        namespace == holder(cell)
                            || holder(cell) == "::"
                                && analysis.ns_var_global_fallback()
                                && own.is_none_or(|own| own.link_target.is_none())
                    }
                    None => own.is_some_and(|own| own.link_target.as_ref() == Some(cell)),
                }
            }
        };
        if same { Frame::Same } else { Frame::Other }
    }

    /// Whether `offset` stands in the script of an `uplevel` that does not name
    /// the global frame.
    pub(in crate::rename_check) fn in_unknown_frame(&self, offset: u32) -> bool {
        self.file.statements.iter().any(|statement| {
            contains(statement.command.span, offset)
                && traits_of(self.file, statement).contains(Traits::EVALUATES_IN_SHIFTED_FRAME)
                && level(statement) != Some("#0")
                && statement
                    .command
                    .argv
                    .iter()
                    .skip(1)
                    .any(|token| token.kind == TokenType::Str && contains(token.span, offset))
        })
    }

    /// Whether the procedure can use variables of the frame that calls it.
    fn reaches_its_caller(&self, procedure: &str, cell: &Cell) -> bool {
        let sees_globals = matches!(cell, Cell::Shared(cell) if holder(cell) == "::");
        self.program.files.iter().any(|file| {
            let definitions = file.document.analysis.proc_declarations(procedure);
            let bodies: Vec<Span> = definitions.map(|procedure| procedure.body_span).collect();
            let is_inside = |offset| bodies.iter().any(|body| contains(*body, offset));
            file.statements.iter().any(|statement| {
                is_inside(statement.command.span.start())
                    && traits_of(file, statement).intersects(
                        Traits::ALIASES_CALLER_FRAME | Traits::EVALUATES_IN_SHIFTED_FRAME,
                    )
                    && (sees_globals || level(statement) != Some("#0"))
            })
        })
    }

    /// The words of `statement` whose computed value names a variable of a
    /// frame that has the renamed one, and those of `runs` that run in one.
    pub(in crate::rename_check) fn cell_uses(
        &self,
        cell: &Cell,
        statement: &Statement,
        runs: Vec<usize>,
        computed: &impl Fn(&usize) -> bool,
    ) -> Vec<usize> {
        let traits = traits_of(self.file, statement);
        let offset = statement.command.span.start();
        let shifts =
            traits.intersects(Traits::ALIASES_CALLER_FRAME | Traits::EVALUATES_IN_SHIFTED_FRAME);
        let is_global = matches!(cell, Cell::Shared(cell) if holder(cell) == "::");
        let links = matches!(cell, Cell::Shared(_)) && self.links_a_name(statement);
        let sees_it = match level(statement).filter(|_| shifts) {
            Some("#0") => is_global,
            Some("0") => self.frame(cell, offset) != Frame::Other,
            _ => shifts || links || self.frame(cell, offset) != Frame::Other,
        };
        let is_name = |index: &usize| {
            let word = Self::word(statement, *index);
            let name = word.split_once('(').map_or(word, |(array, _)| array);
            is_dynamic_word(name)
        };
        let introspects = traits.contains(Traits::INTROSPECTS_BY_NAME)
            && !traits.contains(Traits::REFLECTS_COMMAND_NAMES);
        let names = (1..statement.command.argv.len())
            .filter(computed)
            .filter(|index| {
                let qualified = Self::word(statement, *index).contains("::");
                let links = shifts && *index > usize::from(level(statement).is_some());
                self.names_the_parameter(cell, statement, *index)
                    || (sees_it || qualified && matches!(cell, Cell::Shared(_)))
                        && (is_name(index)
                            && (links
                                || introspects && *index > 1
                                || self.can_have_role(statement, *index, &VARIABLE_ROLES))
                            || self.has_role(statement, *index, &[ArgRole::Expr]))
            });
        // A script can also run later, in the global frame.
        let runs = runs
            .into_iter()
            .filter(|_| sees_it || matches!(cell, Cell::Shared(_)));
        names.chain(runs).collect()
    }
}

/// An edited place whose frame is only known at run time.
pub(in crate::rename_check) fn edits_in_an_unknown_frame(program: &Program<'_>) -> Option<Finding> {
    let Kind::Cell(cell) = &program.target.kind else {
        return None;
    };
    in_files(program, |file| {
        let scan = Scan { program, file };
        file.edits.iter().copied().find(|edit| {
            scan.in_unknown_frame(edit.start())
                || matches!(cell, Cell::Shared(_))
                    && !file.document.source[..edit.start() as usize].ends_with("::")
                    && scan.frame(cell, edit.start()) == Frame::Unknown
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: FRAME.to_owned(),
    })
}
