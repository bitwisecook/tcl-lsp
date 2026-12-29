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

//! The commands a procedure's own text states although it computes them: a
//! variable the procedure only sets to one bare word (`set c set; $c x 1`),
//! and the words of a call that it runs as they are (`proc run {args} {eval
//! $args}`). A diagnostic reads them (#3142). A rewrite does not: a trace or
//! code the module cannot see may change the variable first.

use std::collections::{BTreeSet, HashMap};

use tcl_registry::CommandRegistry;

use super::called_bodies::{LoweredScripts, scalar_read, with_called_bodies};
use super::global_write_info::own_frame_global_writes;
use super::upvar_info::{collect_upvar_targets_with_registry, lower_frame_body};
use crate::command_binding::ModuleCommandBindings;
use crate::ir::{CommandTokens, Procedure, Script, Statement, WordExpr};
use crate::signature_scan::arity::is_variadic_formal_name;

/// How far a procedure's text shows that a call of it writes no variable of
/// another frame, though it computes a command.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum StatedFrame {
    /// It does not.
    #[default]
    No,
    /// Every command it runs stays in its frame.
    Own,
    /// So does every command but the words of its variadic parameter, which
    /// it runs, and which each call states.
    OwnBesideArguments,
}

impl StatedFrame {
    /// Reads a body that is a straight line of registry commands.
    pub(super) fn of(
        procedure: &Procedure,
        registry: &CommandRegistry,
        aliases: &ModuleCommandBindings,
    ) -> Self {
        let Some((body, runs_arguments)) = stated_body(procedure, registry, aliases) else {
            return Self::No;
        };
        if !stays_in_its_frame(
            &body,
            &procedure.params,
            registry,
            aliases,
            &procedure.execution_namespace,
        ) {
            Self::No
        } else if runs_arguments {
            Self::OwnBesideArguments
        } else {
            Self::Own
        }
    }
}

/// Whether `script`, run in a frame of its own, calls no procedure and writes
/// no variable of another frame.
fn stays_in_its_frame(
    script: &Script,
    params: &[String],
    registry: &CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> bool {
    let body = with_called_bodies(
        script,
        registry,
        aliases,
        namespace,
        &LoweredScripts::default(),
    );
    collect_upvar_targets_with_registry(&body, params, registry).is_empty()
        && own_frame_global_writes(&body, registry, None, aliases, namespace, &HashMap::new())
            .is_empty()
}

/// The body of `procedure` with each command it states in place of the call
/// that computes it, and whether it also runs the words of its variadic
/// parameter, which nothing in the body then stands for.
fn stated_body(
    procedure: &Procedure,
    registry: &CommandRegistry,
    aliases: &ModuleCommandBindings,
) -> Option<(Script, bool)> {
    let statements = &procedure.body.statements;
    let mut stated = Vec::with_capacity(statements.len());
    let mut runs_arguments = false;
    for stmt in statements {
        let tokens = match stmt {
            Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. } => {
                tokens.as_ref().filter(|it| it.synthetic.is_none())?
            }
            Statement::AssignConst { .. }
            | Statement::AssignValue { .. }
            | Statement::Return { .. } => {
                stated.push(stmt.clone());
                continue;
            }
            _ => return None,
        };
        if runs_variadic_parameter(tokens, procedure, registry, aliases) {
            runs_arguments = true;
        } else if matches!(
            tokens.word_exprs.first()?,
            WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
        ) {
            stated.push(stmt.clone());
        } else {
            let command = held_word(&tokens.word_exprs[0], procedure)?;
            let mut words = tokens.argv_texts.clone();
            command.clone_into(words.first_mut()?);
            let source = words.join(" ");
            stated.extend(lower_frame_body(&source, registry).top_level.statements);
        }
    }
    Some((Script::from_statements(stated), runs_arguments))
}

/// Whether `tokens` are `eval $args` or `{*}$args`, `args` being the variadic
/// parameter of `procedure`, which does not change it.
fn runs_variadic_parameter(
    tokens: &CommandTokens,
    procedure: &Procedure,
    registry: &CommandRegistry,
    aliases: &ModuleCommandBindings,
) -> bool {
    let runs_a_script = |head: &WordExpr| {
        let targets = aliases.targets(&head.legacy_text(), &procedure.execution_namespace);
        !targets.is_empty()
            && targets.iter().all(|target| {
                target.registry_backed
                    && target.prepended.is_empty()
                    && registry
                        .frame_effect(&target.command)
                        .is_some_and(|effect| {
                            effect.current_frame_script_start(&["$args"], registry) == Some(0)
                        })
            })
    };
    let parameter = match tokens.word_exprs.as_slice() {
        [WordExpr::Expand { word, .. }] => word,
        [head @ WordExpr::Literal { .. }, word] if runs_a_script(head) => word,
        _ => return false,
    };
    scalar(parameter).is_some_and(|name| {
        is_variadic_formal_name(name)
            && procedure.params.last().is_some_and(|last| last == name)
            && writes_of(name, procedure).is_some_and(|values| values.is_empty())
    })
}

/// The bare word every `set` in `procedure` gives the variable `word` reads.
fn held_word<'p>(word: &WordExpr, procedure: &'p Procedure) -> Option<&'p str> {
    let name = scalar(word)?;
    if procedure.params.iter().any(|param| param == name) {
        return None;
    }
    let values: BTreeSet<&str> = writes_of(name, procedure)?.into_iter().collect();
    let mut values = values.into_iter();
    let value = values.next().filter(|value| is_bare(value))?;
    values.next().is_none().then_some(value)
}

/// The values the plain `set`s of `procedure` give `name`, or `None` where a
/// value is computed or another word of the body may name the variable.
fn writes_of<'p>(name: &str, procedure: &'p Procedure) -> Option<Vec<&'p str>> {
    let mut values = Vec::new();
    for stmt in &procedure.body.statements {
        match stmt {
            Statement::AssignConst {
                name: target,
                value,
                ..
            } if target == name => values.push(value.as_str()),
            Statement::AssignValue {
                name: target,
                value,
                ..
            } if target == name => {
                if value.contains(['$', '[', '\\']) {
                    return None;
                }
                values.push(value.as_str());
            }
            Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. } => {
                let words = tokens.as_ref()?.word_exprs.iter();
                if words.map(WordExpr::legacy_text).any(|it| spells(&it, name)) {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(values)
}

/// Whether `text` holds `name` as a word, other than in `$name`.
fn spells(text: &str, name: &str) -> bool {
    let in_name = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        !text[..at].ends_with(|c| in_name(c) || c == '$')
            && !text[..at].ends_with("${")
            && !text[at + name.len()..].starts_with(in_name)
    })
}

fn scalar(word: &WordExpr) -> Option<&str> {
    match word {
        WordExpr::Variable { spelling, .. } => {
            scalar_read(spelling).filter(|name| !name.contains(['(', ':']))
        }
        _ => None,
    }
}

/// Whether `word` means itself in a script, whatever it is joined to.
fn is_bare(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.' | '-' | '+' | '/' | ','))
}

/// Whether `arguments`, the words of a call that its procedure runs in its own
/// frame, stay there.
pub(super) fn arguments_stay(
    arguments: &[&str],
    registry: &CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &str,
) -> bool {
    !arguments.is_empty() && arguments.iter().all(|word| is_bare(word)) && {
        let script = lower_frame_body(&arguments.join(" "), registry).top_level;
        stays_in_its_frame(&script, &[], registry, aliases, namespace)
    }
}
