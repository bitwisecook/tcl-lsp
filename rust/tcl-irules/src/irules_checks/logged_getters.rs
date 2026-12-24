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

//! Raw request getters whose value only reaches the local log.
//!
//! IRULE3102 asks for the normalised form where a route or an access check
//! reads the value. A local log keeps the original request on purpose.

use std::collections::HashSet;

use tcl_analysis::value_shapes::command_substitution_tokens;
use tcl_binding::command_binding::ir::{CommandTokens, Procedure, ProcedureBodyKind};
use tcl_binding::variable_bindings::FunctionSourceTokens as _;
use tcl_lexer::{LexerConfig, Span};
use tcl_registry::CommandSpec;
use tcl_registry::facts::FactView;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::side_effects::SideEffectTarget;
use tcl_source::words::WordExpr;
use tcl_unit::api::{CompilationUnit, FunctionUnit};

struct Query<'a> {
    unit: &'a CompilationUnit,
    registry: FactView<'a>,
}

fn literal(word: &WordExpr) -> Option<&str> {
    match word {
        WordExpr::Literal { text, .. } | WordExpr::BracedLiteral { text, .. } => Some(text),
        _ => None,
    }
}

/// A scalar in the procedure's own frame.
fn local_name(word: &WordExpr) -> Option<&str> {
    literal(word).filter(|name| tcl_syntax::naming::is_bare_var_name(name) && !name.contains(':'))
}

fn local_read(word: &WordExpr) -> Option<&str> {
    let (spelling, _) = word.sole_variable_substitution()?;
    let name = spelling.strip_prefix('$')?;
    Some(
        name.strip_prefix('{')
            .and_then(|name| name.strip_suffix('}'))
            .unwrap_or(name),
    )
}

/// `local0.` to `local7.`, with an optional level.
fn is_local_facility(word: &WordExpr) -> bool {
    literal(word)
        .and_then(|facility| facility.strip_prefix("local"))
        .is_some_and(|suffix| {
            matches!(suffix.as_bytes(), [b'0'..=b'7', b'.', level @ ..]
                if level.iter().all(u8::is_ascii_alphabetic))
        })
}

/// A command name in such a body can resolve to a namespace's own command.
fn in_nested_namespace(procedure: &str) -> bool {
    tcl_syntax::naming::key_segments(procedure).len() > 1
}

fn only_logs(spec: &CommandSpec) -> bool {
    let effects = spec.side_effects.lower_bound();
    spec.taint_log_sink.is_some()
        && !effects.is_empty()
        && effects
            .iter()
            .all(|effect| effect.target == SideEffectTarget::LogIo)
}

/// The command word of `[getter]`, when that is the whole unquoted value.
fn getter(value: &WordExpr, parent: &CommandTokens, config: LexerConfig) -> Option<Span> {
    if !matches!(value, WordExpr::CommandSubstitution { .. }) {
        return None;
    }
    let commands = command_substitution_tokens(value, Some(parent), config)?;
    let [command] = commands.as_slice() else {
        return None;
    };
    let [head] = command.words() else {
        return None;
    };
    literal(head)?;
    Some(head.source().span)
}

impl Query<'_> {
    fn spec(&self, name: &str) -> Option<&'static CommandSpec> {
        tcl_registry::model::ingress::irules_context()
            .context()
            .resolve_spec(self.registry, name)
    }

    /// The command `tokens` names, when nothing in the module rebinds it.
    fn unmoved(&self, tokens: &CommandTokens) -> Option<&'static CommandSpec> {
        let name = literal(tokens.words().first()?)?;
        self.unit
            .command_mutations
            .observed_binding_is_the_builtin(name)
            .then(|| self.spec(name))?
    }

    /// The message of `log localN.level message`.
    fn log_message<'t>(&self, tokens: &'t CommandTokens) -> Option<&'t WordExpr> {
        let [_, facility, message] = tokens.words() else {
            return None;
        };
        (is_local_facility(facility) && self.unmoved(tokens).is_some_and(only_logs))
            .then_some(message)
    }

    /// A new frame that holds the getter's value in scalars, logs them and
    /// returns nothing has no other reader of that value.
    fn log_only_procedure(&self, procedure: &Procedure, config: LexerConfig) -> Option<Span> {
        let mutations = &self.unit.command_mutations;
        // A replaced `proc` could run the body in a frame that already exists.
        if !matches!(
            procedure.body_kind,
            ProcedureBodyKind::Named | ProcedureBodyKind::OriginalDeclaration
        ) || in_nested_namespace(&procedure.qualified_name)
            || !mutations.observed_binding_is_the_builtin("proc")
            || mutations.changes_command_resolution()
        {
            return None;
        }
        let commands = procedure
            .body
            .statements
            .iter()
            .map(|statement| {
                procedure
                    .body
                    .retained_source_tokens_for_statement(statement)
            })
            .collect::<Option<Vec<_>>>()?;
        let [assignment, uses @ .., exit] = commands.as_slice() else {
            return None;
        };
        let hook = |tokens: &CommandTokens| self.unmoved(tokens)?.lowering_hook;
        let [_, target, value] = assignment.words() else {
            return None;
        };
        if hook(assignment) != Some(LoweringHookId::Set)
            || hook(exit) != Some(LoweringHookId::Return)
            || exit.words().len() != 1
        {
            return None;
        }
        let mut copies = HashSet::from([local_name(target)?]);
        let mut logged = false;
        for command in uses {
            let message = self.log_message(command);
            let read = match (message, command.words()) {
                (Some(message), _) => message,
                (None, [_, _, value]) if hook(command) == Some(LoweringHookId::Set) => value,
                _ => return None,
            };
            if !copies.contains(local_read(read)?) {
                return None;
            }
            if message.is_some() {
                logged = true;
            } else if !copies.insert(local_name(&command.words()[1])?) {
                return None;
            }
        }
        logged.then(|| getter(value, assignment, config)).flatten()
    }

    fn direct(&self, function: &FunctionUnit, config: LexerConfig, out: &mut HashSet<Span>) {
        for (&block, contents) in &function.cfg.blocks {
            for index in 0..contents.statements.len() {
                let getter = function
                    .cfg
                    .source_tokens_at(block, index)
                    .and_then(|tokens| getter(self.log_message(tokens)?, tokens, config));
                out.extend(getter.map(|span| function.abs_span(span)));
            }
        }
    }
}

/// The command words of raw getters in `unit` whose value is only logged.
#[must_use]
pub fn logged_getters(unit: &CompilationUnit, registry: FactView<'_>) -> HashSet<Span> {
    let query = Query { unit, registry };
    let module = &unit.ir_module;
    let mut out = HashSet::new();
    for function in unit.analysable_functions() {
        query.direct(function, module.lexer_config, &mut out);
    }
    for (_, procedure) in module.procedures.iter() {
        out.extend(query.log_only_procedure(procedure, module.lexer_config));
    }
    out
}
