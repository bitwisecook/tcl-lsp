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

//! Whether a new name is free, and whether it keeps a method's callers.

use tcl_compiler::analyser::program_objects::is_in_this_document;
use tcl_compiler::analyser::{MethodDef, Scope, ScopeKind};
use tcl_lexer::{Span, TokenType};
use tcl_registry::ArgRole;
use tcl_registry::definer::MemberEffect;

use super::flow::variables_in;
use super::leftovers::Scan;
use super::program::{Family, File, Kind, Program, Statement, Variable};
use super::{Finding, word_places};
use crate::definition::{self as def, MethodBucket};
use crate::member_sites::contains;

/// A definition or a language method that already has the new name.
pub(super) fn taken(program: &Program<'_>, new_name: &str) -> Option<Finding> {
    let (file, span, what) = match &program.target.kind {
        Kind::Class(command) => command_named(program, command, new_name),
        Kind::Procedure(command) => command_named(program, command, new_name)
            .or_else(|| super::ordinary::command_in_the_way(program, command, new_name)),
        Kind::Namespace(_) => None,
        Kind::Cell(cell) => super::ordinary::variable_named(program, cell, new_name),
        Kind::Method(family) => method_named(program, family, new_name),
        Kind::Property(classes) => property_named(program, classes, new_name),
        Kind::Variable(variable) => variable_named(program, variable, new_name),
    }?;
    Some(Finding {
        file,
        span,
        reason: format!("{what} already has the name `{new_name}`"),
    })
}

/// Whether the program calls the command by just `name`.
fn is_written_as(file: &File<'_>, statement: &Statement, name: &str) -> bool {
    let head = statement.command.argv.first();
    head.and_then(|token| file.document.source.get(token.span.start() as usize..))
        .map(|text| text.trim_start_matches("::"))
        .and_then(|text| text.strip_prefix(name))
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || "_:".contains(c)))
}

pub(super) type Taken = (usize, Option<Span>, String);

/// The first file that `find` answers for.
pub(super) fn in_files<T>(
    program: &Program<'_>,
    mut find: impl FnMut(&File<'_>) -> Option<T>,
) -> Option<(usize, T)> {
    program
        .files
        .iter()
        .enumerate()
        .take_while(|_| program.goes_on())
        .find_map(|(index, file)| find(file).map(|found| (index, found)))
}

fn command_named(program: &Program<'_>, command: &str, new_name: &str) -> Option<Taken> {
    let old = tcl_syntax::naming::key_tail(command);
    let qualified = format!("{}{new_name}", command.strip_suffix(old)?);
    let class = || {
        in_files(program, |file| {
            let class = file.document.analysis.all_classes.get(&qualified)?;
            is_in_this_document(class.name_span).then_some(class.name_span)
        })
        .map(|(file, span)| (file, Some(span), "a class".to_owned()))
    };
    let procedure = || {
        in_files(program, |file| {
            let procedure = file.document.analysis.all_procs.get(&qualified)?;
            Some(procedure.name_span)
        })
        .map(|(file, span)| (file, Some(span), "a procedure".to_owned()))
    };
    let command = || {
        in_files(program, |file| {
            let analysis = file.document.analysis;
            let known = analysis.command_aliases.contains_key(&qualified)
                || analysis
                    .instance_command_bindings
                    .iter()
                    .any(|binding| binding.qualified_name == qualified);
            let called = file.statements.iter().find(|statement| {
                statement.definition.is_none()
                    && matches!(program.target.kind, Kind::Class(_))
                    && is_written_as(file, statement, new_name)
            });
            called
                .or_else(|| {
                    let mut statements = file.statements.iter();
                    statements.find(|statement| binds_command(file, statement, &qualified))
                })
                .map(|statement| Some(statement.command.span))
                .or(known.then_some(None))
        })
        .map(|(file, span)| (file, span, "a command".to_owned()))
    };
    class().or_else(procedure).or_else(command)
}

/// Whether the statement makes the command `qualified`: a new name of another
/// command, or an alias.
fn binds_command(file: &File<'_>, statement: &Statement, qualified: &str) -> bool {
    let Some((head, args)) = statement.command.texts.split_first() else {
        return false;
    };
    if statement.definition.is_some() {
        return false;
    }
    tcl_compiler::alias::created_command_names(file.document.registry, head, args)
        .iter()
        .any(|name| {
            file.command_named(name, statement.command.span.start(), |name| {
                name == qualified
            })
            .is_some()
        })
}

fn method_named(program: &Program<'_>, family: &Family, new_name: &str) -> Option<Taken> {
    let class = program.hierarchy.classes.values().find(|class| {
        let same_table = match family.bucket {
            MethodBucket::Instance => class.methods.contains_key(new_name),
            MethodBucket::Class => class.class_methods.contains_key(new_name),
        };
        // An object answers the class methods of its class too.
        let other_table = class
            .class_methods
            .get(new_name)
            .is_some_and(|method| !method.is_self_method)
            || family.bucket == MethodBucket::Class && class.methods.contains_key(new_name);
        let worded = class.exports.contains(new_name)
            || class.unexports.contains(new_name)
            || class.class_exports.contains(new_name)
            || class.class_unexports.contains(new_name);
        (same_table || other_table || worded)
            && program.is_related(&class.qualified_name, &family.classes)
    });
    if let Some(class) = class {
        let what = format!("a method of `{}`", class.qualified_name);
        let place = in_files(program, |file| {
            let class = file
                .document
                .analysis
                .all_classes
                .get(&class.qualified_name)?;
            class
                .methods
                .get(new_name)
                .or_else(|| class.class_methods.get(new_name))
                .map(|method| method.name_span)
                .filter(|span| is_in_this_document(*span))
        });
        return Some(match place {
            Some((file, span)) => (file, Some(span), what),
            None => (0, None, what),
        });
    }
    let of_object = in_files(program, |file| {
        let (object, record) = file
            .document
            .analysis
            .object_methods
            .iter()
            .flat_map(|(object, records)| records.iter().map(move |record| (object, record)))
            .find(|(object, record)| {
                record.def.name == new_name
                    && is_in_this_document(record.def.name_span)
                    && file
                        .receiver_named(object, record.objdefine_offset)
                        .is_none_or(|(class, _)| program.is_related(&class, &family.classes))
            })?;
        Some((record.def.name_span, format!("a method of `{object}`")))
    });
    if let Some((file, (span, what))) = of_object {
        return Some((file, Some(span), what));
    }
    in_files(program, |file| {
        family
            .classes
            .iter()
            .any(|class| file.document.overrides_built_in(class, new_name))
            .then_some(())
    })
    .map(|(file, ())| {
        (
            file,
            None,
            "a method that Tcl gives every object".to_owned(),
        )
    })
}

fn property_named(program: &Program<'_>, classes: &[String], new_name: &str) -> Option<Taken> {
    in_files(program, |file| {
        let property = classes
            .iter()
            .filter_map(|class| file.document.analysis.all_classes.get(class))
            .find_map(|class| class.properties.get(new_name))?;
        is_in_this_document(property.name_span).then_some(property.name_span)
    })
    .map(|(file, span)| (file, Some(span), "a property".to_owned()))
}

/// A variable of the same objects, or one of a method that would become the
/// object's own.
fn variable_named(program: &Program<'_>, variable: &Variable, new_name: &str) -> Option<Taken> {
    in_files(program, |file| {
        crate::instance_variables::words_naming(file.document, new_name)
            .iter()
            .find(|word| variable.classes.iter().any(|class| class == word.class_q))
            .map(|word| word.span)
            .or_else(|| {
                local_variable(
                    file,
                    &variable.classes,
                    new_name,
                    &file.document.analysis.global_scope,
                    0,
                )
            })
            .or_else(|| asked_in_methods(program, file, &variable.classes, new_name))
            .or_else(|| {
                variable
                    .of_object
                    .iter()
                    .find_map(|definition| written_in(file, *definition, new_name))
            })
    })
    .map(|(file, span)| (file, Some(span), "a variable of these methods".to_owned()))
}

/// The first word in a method of `classes` that reads `name`, or asks whether
/// it exists, where no variable of that name is known: `info exists name`.
fn asked_in_methods(
    program: &Program<'_>,
    file: &File<'_>,
    classes: &[String],
    name: &str,
) -> Option<Span> {
    let scan = Scan { program, file };
    let analysis = file.document.analysis;
    let roles = [ArgRole::VarRead, ArgRole::VarWrite, ArgRole::VarCell];
    file.statements.iter().find_map(|statement| {
        let command = &statement.command;
        let at = command.span.start();
        if !file.document.in_member_body(at)
            || !def::enclosing_class_at(analysis, at)
                .is_some_and(|class| classes.iter().any(|known| known == class))
        {
            return None;
        }
        (1..command.argv.len())
            .find(|index| {
                let word = Scan::word(statement, *index);
                let (read, _) = word.split_once('(').unwrap_or((word, ""));
                let is_code = command.argv[*index].kind != TokenType::Str
                    || scan.has_role(statement, *index, &[ArgRole::Expr]);
                read == name && scan.has_role(statement, *index, &roles)
                    || is_code && variables_in(word).iter().any(|read| read == name)
            })
            .map(|index| command.argv[index].span)
    })
}

/// The first place in `region` that writes `name` as a word.
fn written_in(file: &File<'_>, region: Span, name: &str) -> Option<Span> {
    let at = word_places(file.text(region), name).next()?;
    let start = region.start() + u32::try_from(at).ok()?;
    Some(Span::new(start, start + u32::try_from(name.len()).ok()?))
}

fn local_variable(
    file: &File<'_>,
    classes: &[String],
    name: &str,
    scope: &Scope,
    depth: u32,
) -> Option<Span> {
    if crate::MAX_SCOPE_WALK_DEPTH.exceeded(depth) {
        return None;
    }
    let of_class = || {
        scope
            .body_span
            .and_then(|body| def::enclosing_class_at(file.document.analysis, body.start()))
            .is_some_and(|class| classes.iter().any(|known| known == class))
    };
    if scope.kind == ScopeKind::Method
        && let Some(variable) = scope.variables.get(name)
        && of_class()
    {
        return Some(variable.definition_span);
    }
    scope
        .children
        .iter()
        .find_map(|child| local_variable(file, classes, name, child, depth + 1))
}

/// A use of the method from outside its object, when Tcl exports only one of
/// the two names: it calls a method from outside only if it is exported, and
/// that is the default for a name that starts with a small letter.
pub(super) fn changes_export(program: &Program<'_>, new_name: &str) -> Option<Finding> {
    let Kind::Method(family) = &program.target.kind else {
        return None;
    };
    let grammar = in_files(program, |file| {
        family
            .classes
            .iter()
            .find_map(|class| file.document.grammar(class))
    })
    .map(|(_, grammar)| grammar);
    let is_exported = |name: &str| match grammar {
        Some(grammar) => grammar.member_default_exported(name),
        None => super::starts_small(name),
    };
    let old = &program.target.name;
    let exported = is_exported(new_name);
    if is_exported(old) == exported
        || family
            .classes
            .iter()
            .all(|class| says_visibility(program, class, family.bucket, old))
            && !is_used_before_export(program)
    {
        return None;
    }
    let (file, span) = in_files(program, |file| {
        file.edits
            .iter()
            .copied()
            .find(|edit| !is_inside_use(file, *edit))
            .or_else(|| {
                file.statements
                    .iter()
                    .find(|statement| lists_members(file, statement))
                    .map(|statement| statement.command.span)
            })
    })?;
    let reason = if exported {
        "a method whose name starts with a small letter can be called from outside its object, \
         and this place would change"
    } else {
        "Tcl hides a method whose name does not start with a small letter, and this place uses \
         it from outside its object"
    };
    Some(Finding {
        file,
        span: Some(span),
        reason: reason.to_owned(),
    })
}

/// Whether the class exports or hides the method by a word of its own, which
/// the rename changes with it.
fn says_visibility(program: &Program<'_>, class: &str, bucket: MethodBucket, name: &str) -> bool {
    program.class(class).is_some_and(|class| match bucket {
        MethodBucket::Instance => class.exports.contains(name) || class.unexports.contains(name),
        MethodBucket::Class => {
            class.class_exports.contains(name) || class.class_unexports.contains(name)
        }
    })
}

/// Whether the method can be used from outside its object before a statement
/// exports or hides it. The command that declares it can do both at once. A
/// later statement is only certain to come first for the calls below it in its
/// own file, because a procedure can be called earlier. A list of the methods
/// can be asked for at any time.
fn is_used_before_export(program: &Program<'_>) -> bool {
    let is_late = program.files.iter().any(|file| {
        file.edits.iter().any(|edit| {
            declares(file, *edit)
                && !file.edits.iter().any(|other| {
                    says_visibility_at(file, *other)
                        && defining_command(file, *other) == defining_command(file, *edit)
                })
        })
    });
    is_late
        && program.files.iter().any(|file| {
            let first = file
                .edits
                .iter()
                .filter(|edit| says_visibility_at(file, **edit))
                .map(|edit| edit.start())
                .min();
            let procedures = file.document.analysis.all_procs.values();
            let bodies: Vec<Span> = procedures
                .map(|procedure| procedure.body_span)
                .chain(file.methods().map(|method| method.body_span))
                .collect();
            let mut statements = file.statements.iter();
            statements.any(|statement| lists_members(file, statement))
                || file.edits.iter().any(|edit| {
                    !is_inside_use(file, *edit)
                        && (first.is_none_or(|first| edit.start() < first)
                            || bodies.iter().any(|body| contains(*body, edit.start())))
                })
        })
}

fn says_visibility_at(file: &File<'_>, edit: Span) -> bool {
    file.statement_at(edit.start())
        .and_then(|(statement, _)| statement.definition.as_ref()?.member)
        .is_some_and(|member| member.effect == MemberEffect::Visibility)
}

/// The command, such as `oo::define C {…}`, whose definition holds the edit.
fn defining_command(file: &File<'_>, edit: Span) -> Option<Span> {
    let commands = file.statements.iter();
    commands
        .filter(|statement| statement.definition.is_none())
        .map(|statement| statement.command.span)
        .filter(|span| contains(*span, edit.start()))
        .min_by_key(|span| span.end() - span.start())
}

/// Whether the edited word declares the method, stands in a definition, or
/// calls it through `my`.
fn is_inside_use(file: &File<'_>, edit: Span) -> bool {
    let Some((statement, index)) = file.statement_at(edit.start()) else {
        return false;
    };
    if statement.definition.is_some() || declares(file, edit) {
        return true;
    }
    let texts = &statement.command.texts;
    let registry = file.document.registry;
    let builds_call = registry.get(statement.command.name()).is_some_and(|spec| {
        spec.traits.intersects(
            tcl_registry::Traits::BUILDS_SELF_METHOD_PREFIX
                .union(tcl_registry::Traits::TCLOO_BINDS_METHOD_ALIAS),
        )
    });
    builds_call
        || index
            .checked_sub(1)
            .and_then(|before| texts.get(before))
            .is_some_and(|word| {
                def::is_self_dispatch_keyword(word) || registry.dispatches_on_class_of_object(word)
            })
}

fn declares(file: &File<'_>, edit: Span) -> bool {
    file.methods().any(|method: &MethodDef| {
        method.name_span.start() <= edit.start() && edit.end() <= method.name_span.end()
    })
}

pub(super) fn lists_members(file: &File<'_>, statement: &Statement) -> bool {
    let command = &statement.command;
    let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
    file.document
        .registry
        .lists_member_names(command.name(), &args)
}
