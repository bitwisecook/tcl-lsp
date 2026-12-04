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

//! The locals a function body binds to storage outside its frame, or traces
//! writes to, as its supplied source metadata declares them.

use std::collections::HashSet;
use tcl_binding::command_binding::cfg::Function as CfgFunction;
use tcl_binding::command_binding::ir::Statement;
use tcl_registry::facts::FactView;

/// Supplied availability refines original alias and write-trace declarations.
/// Missing or foreign metadata contributes no declarations; callers must not
/// interpret this absence as completed lookup or an unobserved physical cell.
#[must_use]
pub fn scan_scope_aliases_with_metadata_context(
    cfg: &CfgFunction,
    registry: FactView<'_>,
    context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'_>>,
) -> HashSet<String> {
    let mut aliases = HashSet::new();
    let Some(context) = context.filter(|context| context.matches_registry(registry)) else {
        return aliases;
    };
    for statement in cfg.blocks.values().flat_map(|block| &block.statements) {
        let Some(invocation) =
            tcl_binding::registry_invocation::resolved_statement_invocation_with_metadata_context(
                registry,
                Some(context),
                statement,
            )
        else {
            continue;
        };
        if let Some(transitions) = invocation.facts.state_transitions.declared() {
            for fact in transitions.facts() {
                if let tcl_registry::StateTransition::VariableCellAlias(alias) = &fact.transition
                    && let Some(local) = alias.local.literal()
                {
                    aliases.insert(local.to_owned());
                }
            }
        }
        aliases.extend(statement_write_trace_targets(
            statement,
            registry,
            Some(context),
        ));
    }
    aliases
}

/// The variables `statement` adds or removes a write trace on, where its
/// supplied metadata declares the trace; empty for missing or foreign
/// metadata.
#[must_use]
pub fn statement_write_trace_targets(
    statement: &Statement,
    registry: FactView<'_>,
    context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'_>>,
) -> Vec<String> {
    let Some(context) = context.filter(|context| context.matches_registry(registry)) else {
        return Vec::new();
    };
    let Some(invocation) =
        tcl_binding::registry_invocation::resolved_statement_invocation_with_metadata_context(
            registry,
            Some(context),
            statement,
        )
    else {
        return Vec::new();
    };
    let Some(transitions) = invocation.facts.state_transitions.declared() else {
        return Vec::new();
    };
    transitions.facts().iter().filter_map(|fact| {
        let tcl_registry::StateTransition::Trace(trace) = &fact.transition else { return None; };
        let (target, operations) = match trace { tcl_registry::TraceTransition::Add { target, operations, .. } | tcl_registry::TraceTransition::Remove { target, operations, .. } => (target, operations) };
        let tcl_registry::TraceTarget::Variable(target) = target else { return None; };
        if matches!(operations, tcl_registry::TraceOperationSet::Known(operations) if !operations.contains(&tcl_registry::TraceOperation::Write)) { return None; }
        target.literal().map(str::to_owned)
    }).collect()
}
