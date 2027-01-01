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

//! Writes that a write trace undoes: its command unsets the variable.

use tcl_registry::frame_effect::FrameLevel;
use tcl_registry::value_transfer::Existence;
use tcl_registry::{
    CommandRegistry, InvocationWord, InvocationWords, StateTransition, TraceOperation,
    TraceOperationSet, TraceTarget, TraceTransition, TransitionSubject, VariableAliasTarget,
};

use super::super::helpers::UndefIndexMaps;
use crate::certain_writes::existence_after;
use crate::compilation_unit::FunctionUnit;
use crate::interprocedural::ModuleProcedures;
use crate::ir::{Procedure, Statement};
use crate::ir_helpers::{CommandWord, evaluated_command_substitutions, text_command_substitutions};
use crate::lowering::trace_transitions;
use crate::sccp::FoldTrust;
use crate::segmenter::segment_commands_with_offset_and_config;
use crate::ssa::{SsaBlock, Version};

/// Count the first write of a variable after `trace add variable … write` in
/// the same block as an `unset`, where the trace's command leaves the variable
/// unset (#3126). That also takes the trace off, so a later write stays.
pub(in super::super) fn mark_writes_a_trace_undoes(
    fu: &FunctionUnit,
    (module, registry): (Option<&ModuleProcedures<'_>>, &CommandRegistry),
    maps: &mut UndefIndexMaps,
) {
    let Some(module) = module else {
        return;
    };
    let blocks = || fu.ssa.blocks.values();
    // Another trace on the variable may set it again.
    let traced_once = |name: &str| {
        let statements = blocks().flat_map(|block| &block.statements);
        let traces = statements.filter(|entry| match &entry.statement {
            Statement::Call { command, args, .. } => {
                let targets = trace_transitions(command, args, registry);
                targets.iter().any(|transition| {
                    matches!(transition, TraceTransition::Add {
                        target: TraceTarget::Variable(target), ..
                    } if target.literal().is_none_or(|target| target == name))
                })
            }
            _ => false,
        });
        traces.count() == 1
    };
    for block in blocks() {
        for index in 0..block.statements.len() {
            let Some(trace) = write_trace(&block.statements[index].statement, registry) else {
                continue;
            };
            if let Some(version) = next_write(block, index, (fu, &trace), registry)
                && traced_once(&trace.name)
                && undoes_the_write(fu, (module, registry), &trace)
            {
                maps.killed.insert((trace.name, version));
            }
        }
    }
}

/// A write trace on a plain variable.
struct WriteTrace<'s> {
    /// The command that set it.
    tracer: &'s str,
    name: String,
    /// The command it runs, as a prefix.
    prefix: String,
}

fn write_trace<'s>(statement: &'s Statement, registry: &CommandRegistry) -> Option<WriteTrace<'s>> {
    let Statement::Call { command, args, .. } = statement else {
        return None;
    };
    trace_transitions(command, args, registry)
        .into_iter()
        .find_map(|transition| match transition {
            TraceTransition::Add {
                target: TraceTarget::Variable(TransitionSubject::Literal(name)),
                operations: TraceOperationSet::Known(operations),
                prefix: TransitionSubject::Literal(prefix),
            } if operations.contains(&TraceOperation::Write) && !name.contains(['(', ':']) => {
                Some(WriteTrace {
                    tracer: command,
                    name,
                    prefix,
                })
            }
            _ => None,
        })
}

/// The version that the first write of `name` after `index` makes, where only
/// builtins run up to it and none changes a trace.
fn next_write(
    block: &SsaBlock,
    index: usize,
    (fu, trace): (&FunctionUnit, &WriteTrace<'_>),
    registry: &CommandRegistry,
) -> Option<Version> {
    let symbol = fu.ssa.var_symbol(&trace.name)?;
    for entry in &block.statements[index + 1..] {
        let statement = &entry.statement;
        let embedded = evaluated_command_substitutions(statement, registry);
        let own = match statement {
            Statement::Call { command, .. } => {
                command != trace.tracer && registry.get(command).is_some()
            }
            Statement::AssignConst { .. }
            | Statement::AssignExpr { .. }
            | Statement::AssignValue { .. }
            | Statement::Incr { .. } => true,
            _ => false,
        };
        let mut commands = embedded.all_commands();
        if !own || !commands.all(|words| is_builtin(words, trace.tracer, registry)) {
            return None;
        }
        if let Some(&version) = entry.defs.get(&symbol) {
            return (!matches!(statement, Statement::Call { .. })).then_some(version);
        }
    }
    None
}

/// Whether `words` call a command of the registry that is not `tracer`.
fn is_builtin(words: &[CommandWord], tracer: &str, registry: &CommandRegistry) -> bool {
    words.first().is_none_or(|head| {
        (head.literal()).is_some_and(|head| head != tracer && registry.get(head).is_some())
    })
}

/// Whether the trace command `prefix`, run after a write of `name`, leaves the
/// variable unset on every path.
fn undoes_the_write(
    fu: &FunctionUnit,
    (module, registry): (&ModuleProcedures<'_>, &CommandRegistry),
    WriteTrace {
        tracer,
        name,
        prefix,
    }: &WriteTrace<'_>,
) -> bool {
    let (script, local) = match module.resolve(prefix, &fu.name, FoldTrust::ObservedBindings) {
        Some(callee) => {
            let Some(found) = (module.procedure(&callee))
                .and_then(|procedure| body_after_link(procedure, name, registry))
            else {
                return false;
            };
            found
        }
        None => (format!("{prefix} {name} {{}} write"), name.clone()),
    };
    let embedded = text_command_substitutions(&format!("[{script}]"), registry);
    let mut commands = embedded.all_commands();
    commands.all(|words| is_builtin(words, tracer, registry))
        && !fu.cfg.rebound_builtins.may_be_named_in(&script)
        && existence_after(
            &format!("set {local} 1\n{script}"),
            &local,
            (&fu.cfg, registry),
        ) == Existence::Unbound
}

/// What `procedure` runs after a first command that links a local to `name` in
/// the frame of the write, and that local.
fn body_after_link(
    procedure: &Procedure,
    name: &str,
    registry: &CommandRegistry,
) -> Option<(String, String)> {
    let params = procedure.params.as_slice();
    if params.len() != 3 && params != ["args"] {
        return None;
    }
    let body = procedure.body_source.as_deref()?;
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let first = segment_commands_with_offset_and_config(body, 0, config)
        .into_iter()
        .next()?;
    let given = [format!("${}", params[0]), format!("${{{}}}", params[0])];
    let texts: Vec<&str> = (first.texts.iter())
        .map(|text| {
            if params.len() == 3 && given.contains(text) {
                name
            } else {
                text.as_str()
            }
        })
        .collect();
    let (head, args) = texts.split_first()?;
    if args.iter().any(|text| text.contains(['$', '['])) {
        return None;
    }
    let words: Vec<_> = args
        .iter()
        .map(|text| InvocationWord::Literal(text))
        .collect();
    let words = InvocationWords::structured(InvocationWord::Literal(head), &words);
    let call = registry
        .resolve_structured_invocation(words, registry.own_surface_query())
        .resolved()?;
    let links = call.state_transitions();
    let local = links.facts().iter().find_map(|fact| {
        let StateTransition::VariableCellAlias(alias) = &fact.transition else {
            return None;
        };
        let VariableAliasTarget::CallerSelectedFrame {
            frame,
            variable: TransitionSubject::Literal(variable),
        } = &alias.target
        else {
            return None;
        };
        let TransitionSubject::Literal(local) = &alias.local else {
            return None;
        };
        (variable == name && frame.frame_level(registry) == Some(FrameLevel::Relative(1)))
            .then(|| local.clone())
    })?;
    let rest = body.get(first.span.end() as usize..)?;
    Some((rest.trim_start_matches(';').to_owned(), local))
}
