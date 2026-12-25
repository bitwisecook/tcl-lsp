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

//! Sink warnings inside the scripts that opaque statements hold.

use super::super::withdrawn_scripts::WithdrawnScript;
use super::super::withdrawn_writes::MAX_SCRIPT_DEPTH;
use super::super::*;
use super::isolated_scripts::{
    ambient_command_setup, build_isolated_taint_unit, fresh_nested_name, replayed_warnings,
};
use super::rebound_head;
use super::validators::ValidatorGuards;

/// The function whose opaque statements are read again.
pub(super) struct ReplayedFunction<'a> {
    pub(super) cfg: &'a CfgFunction,
    pub(super) ssa: &'a SsaFunction,
    pub(super) guards: &'a ValidatorGuards<'a>,
    /// The words the function passes as arguments, any of which it may rebind.
    pub(super) rebound: &'a HashSet<String>,
}

/// Check the scripts that the function's opaque statements hold.
pub(super) fn emit_withdrawn_script_warnings<
    S: std::hash::BuildHasher,
    E: std::hash::BuildHasher,
    H: std::hash::BuildHasher,
>(
    function: &ReplayedFunction<'_>,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    executable_blocks: &HashSet<BlockId, E>,
    context: &SinkWarningContext<'_, H>,
    command_head_ctx: Option<CommandHeadContext<'_>>,
    warnings: &mut Vec<TaintWarning>,
) {
    let Some(writes) = context.withdrawn_writes else {
        return;
    };
    if context.source.script_depth() >= MAX_SCRIPT_DEPTH {
        return;
    }
    let held = held_values(writes, taints, function.ssa);
    let statements = cfg_order(function.cfg)
        .into_iter()
        .filter(|block| executable_blocks.contains(block))
        .filter_map(|block| Some((block, function.ssa.blocks.get(&block)?)))
        .flat_map(|(block, data)| {
            data.statements
                .iter()
                .map(move |statement| (block, statement))
        })
        .filter(|(_, statement)| rebound_head(&statement.statement, function.rebound).is_none());
    for (block, statement) in statements {
        let mut found =
            withdrawn_script_warnings(statement, &held, function.ssa, context, command_head_ctx);
        function.guards.retain_unvalidated(
            block,
            &statement.uses,
            context.shadowed_builtins,
            &mut found,
            0,
        );
        for warning in found {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
    }
}

/// The warnings inside the script that `statement` holds. A name there may read
/// any version of the variable or any write of it, as `held` states.
fn withdrawn_script_warnings<H: std::hash::BuildHasher>(
    statement: &SsaStatement,
    held: &HashMap<String, TaintLattice>,
    ssa: &SsaFunction,
    context: &SinkWarningContext<'_, H>,
    command_head_ctx: Option<CommandHeadContext<'_>>,
) -> Vec<TaintWarning> {
    let Some(script) = statement
        .statement
        .tokens()
        .and_then(|tokens| WithdrawnScript::of(tokens, context.registry))
    else {
        return Vec::new();
    };
    let span = statement.statement.span();
    let Some(setup) = command_setup(&script, span, context, command_head_ctx) else {
        return Vec::new();
    };
    let values = read_values(&script, held, ssa, context);
    let (source, seeds) = replay_source(&script.text, &setup, values);
    let base = source.rfind(&script.text);
    let mut warnings = replayed_warnings(&source, &seeds, span, context, command_head_ctx);
    for warning in &mut warnings {
        let within = |offset: u32| usize::try_from(offset).ok()?.checked_sub(base?);
        warning.span = within(warning.span.start())
            .zip(within(warning.span.end()))
            .and_then(|(start, end)| script.document_span(start, end))
            .unwrap_or(span);
        warning.replacement = None;
        warning.fixes.clear();
    }
    warnings
}

/// What each variable may hold at any point of the function.
fn held_values<S: std::hash::BuildHasher>(
    writes: &HashMap<String, TaintLattice>,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    ssa: &SsaFunction,
) -> HashMap<String, TaintLattice> {
    let mut held = writes.clone();
    for ((symbol, _), taint) in taints {
        held.entry(ssa.var_name(*symbol).to_owned())
            .and_modify(|value| *value = value.join(*taint))
            .or_insert(*taint);
    }
    held
}

fn read_values<H>(
    script: &WithdrawnScript,
    held: &HashMap<String, TaintLattice>,
    ssa: &SsaFunction,
    context: &SinkWarningContext<'_, H>,
) -> Vec<(String, TaintLattice)> {
    let mut names = all_argument_candidates(&script.text, context.source.config, ssa);
    names.extend(held.keys().cloned());
    names.retain(|name| script.text.contains(name.as_str()));
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| {
            let taint = held.get(&name).copied().unwrap_or(TaintLattice::clean());
            (name, taint)
        })
        .collect()
}

fn command_setup<H: std::hash::BuildHasher>(
    script: &WithdrawnScript,
    span: Span,
    context: &SinkWarningContext<'_, H>,
    command_head_ctx: Option<CommandHeadContext<'_>>,
) -> Option<String> {
    let Some(head_context) = command_head_ctx.filter(|head_context| {
        !(head_context.identities.is_empty() && context.shadowed_builtins.is_empty())
    }) else {
        return Some(String::new());
    };
    build_isolated_taint_unit(&script.text, context)
        .ok_or(UnavailableTaintReplayReason::SourceMetadata)
        .and_then(|unit| {
            ambient_command_setup(
                &unit,
                head_context.identities,
                span.start(),
                context.shadowed_builtins,
                context.registry,
                context.source.metadata,
                context.source.allows_nominal_metadata(),
            )
        })
        .map_err(|reason| context.unavailable_replay(span, reason, command_head_ctx))
        .ok()
}

/// Put the script in a procedure of its own. Nothing calls the procedure, so
/// its parameters are unknown and rule out no branch.
fn replay_source(
    script: &str,
    command_setup: &str,
    values: Vec<(String, TaintLattice)>,
) -> (String, HashMap<String, TaintLattice>) {
    let text = format!("{command_setup}{script}");
    let procedure = fresh_nested_name(&text, "__tcl_lsp_withdrawn");
    let mut parameters = Vec::new();
    let mut body = String::new();
    let mut seeds = HashMap::new();
    for (index, (name, taint)) in values.into_iter().enumerate() {
        let parameter = fresh_nested_name(&text, &format!("__tcl_lsp_held_{index}"));
        let _ = writeln!(
            body,
            "set {} ${parameter}",
            tcl_syntax::list::list_element(&name)
        );
        seeds.insert(parameter.clone(), taint);
        parameters.push(parameter);
    }
    body.push_str(&text);
    let source = format!(
        "::proc {procedure} {{{}}} {}\n",
        parameters.join(" "),
        tcl_syntax::list::list_element(&body),
    );
    (source, seeds)
}
