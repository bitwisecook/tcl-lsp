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

//! Sequential conditional outputs with independently closed physical stores.

use super::{
    Arc, ModuleCommandBindings, SourceExecutionContext, SourceNativeInvocation, SourceOutcomes,
};
use crate::var_resolve::{ContentsPresence, ResolveContext, RootContentsKind};
use tcl_names::place::{CellOwner, Place, PlaceKind};
use tcl_registry::facts::FactView;
use tcl_registry::{
    completion::CompletionCode, completion_route::InvocationCompletionRoute as Route,
    variable_output::VariableOutputCommitment,
};

pub(super) fn walk_known_outputs(
    native: SourceNativeInvocation<'_>,
    facts: &tcl_registry::InvocationFacts,
    state: &mut ModuleCommandBindings,
    context: SourceExecutionContext<'_>,
) -> Option<SourceOutcomes> {
    let arguments = native.invocation.arguments();
    let outputs = facts.successful_variable_output_commitments(arguments)?;
    if outputs.is_empty()
        || outputs
            .iter()
            .any(|(_, commitment)| *commitment == VariableOutputCommitment::MayWrite)
    {
        return None;
    }
    let mut candidate = super::boxed_source_branch(state);
    for (index, commitment) in outputs {
        if commitment == VariableOutputCommitment::Unchanged {
            continue;
        }
        let target =
            crate::variable_bindings::variable_output_operand_access_with_original_operands(
                facts,
                arguments,
                index,
                &candidate.source_variables,
                context.registry,
                native.original_variable_operands,
            );
        if target.observed || target.dynamic || target.cell.is_none() {
            return None;
        }
        if candidate.source_variables.native_store_would_error(&target) {
            *state = *candidate;
            return Some(SourceOutcomes::invocation(
                state,
                Route::Tcl(CompletionCode::Error),
            ));
        }
        if !store_is_closed(&target, &candidate.source_variables, context.registry) {
            return None;
        }
        let source = candidate.current_source_origin.clone();
        let variables = Arc::make_mut(&mut candidate.source_variables);
        variables.set_contents_write_source(source);
        variables.publish_captured_store(&target, None, context.invocation_offset);
    }
    *state = *candidate;
    Some(SourceOutcomes::invocation(
        state,
        Route::Tcl(CompletionCode::Ok),
    ))
}

pub(super) fn store_is_closed(
    target: &Place,
    variables: &ResolveContext,
    registry: FactView<'_>,
) -> bool {
    let Some(cell) = &target.cell else {
        return false;
    };
    if variables.dynamic_bindings || cell.generation == tcl_names::place::CellGeneration::Unknown {
        return false;
    }
    match &cell.owner {
        CellOwner::Activation(owner) if variables.activation.as_ref() == Some(owner) => {}
        CellOwner::Namespace(namespace) if variables.known_namespaces.contains(namespace) => {}
        CellOwner::NamespaceIdentity(namespace)
            if variables.namespace_identities.contains(namespace.as_ref()) => {}
        _ => return false,
    }
    let presence = variables.contents_presence(target);
    match (
        variables
            .invocation_dialect
            .and_then(|dialect| dialect.variable_container_model),
        target.kind,
    ) {
        (Some(tcl_dialect::VariableContainerModel::DictionaryValue), PlaceKind::Scalar) => {
            matches!(
                presence,
                ContentsPresence::Defined | ContentsPresence::Undefined
            )
        }
        (Some(tcl_dialect::VariableContainerModel::DistinctArray), PlaceKind::Scalar) => {
            presence == ContentsPresence::Undefined
                || variables.root_contents_kind(target) == Some(RootContentsKind::Scalar)
        }
        (Some(tcl_dialect::VariableContainerModel::DistinctArray), PlaceKind::ArrayElem) => {
            target
                .index
                .as_ref()
                .is_some_and(|index| index.kind == tcl_names::place::IndexKind::Literal)
                && (variables.root_contents_kind(target) == Some(RootContentsKind::Array)
                    || variables.contents_presence(&target.base()) == ContentsPresence::Undefined)
                && !variables
                    .variable_observers_at(target, tcl_registry::TraceOperation::Write, registry)
                    .unknown_residual
        }
        _ => false,
    }
}
