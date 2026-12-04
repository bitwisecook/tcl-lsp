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

//! Execution trace hazards from the same selected invocation and original target.

use super::{InvocationMetadataContext, resolved_handler_invocation_with_metadata_context};
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_registry::facts::FactView;
use tcl_registry::{StateTransition, TraceTarget, TraceTransition, TransitionSubject};

/// Read the purpose issued by the original binding, after its complete source
/// metadata join. Raw input eligibility never downgrades a Native point.
fn original_trace_source_purpose(
    registry: FactView<'_>,
    metadata: InvocationMetadataContext<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
) -> Option<crate::command_binding::OriginalInvocationSourcePurpose> {
    tokens
        .source_binding()?
        .original_invocation_source_purpose(tokens, metadata, registry)
}

/// Possible trace keys, never a target binding or successful registration.
/// Native inputs require the genuine frozen non-head operand and retained
/// lookup geometry. Missing or noninjective geometry leaves the hazard dynamic.
/// Explicit Logical/standalone source advice has its separate written grammar.
pub(crate) fn original_execution_trace_keys(
    registry: FactView<'_>,
    metadata: InvocationMetadataContext<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
    subject: &TransitionSubject,
) -> Option<Vec<String>> {
    let purpose = original_trace_source_purpose(registry, metadata, tokens)?;
    if purpose == crate::command_binding::OriginalInvocationSourcePurpose::AuthoredSimulation {
        return None;
    }
    let selected =
        resolved_handler_invocation_with_metadata_context(registry, Some(metadata), tokens)?;
    let joined = selected.facts.state_transitions.declared()?.facts().iter().any(|fact| {
        matches!(&fact.transition,
            StateTransition::Trace(TraceTransition::Add { target: TraceTarget::Execution(original), .. }
                | TraceTransition::Remove { target: TraceTarget::Execution(original), .. })
            if original == subject)
    });
    if !joined {
        return None;
    }
    if matches!(
        purpose,
        crate::command_binding::OriginalInvocationSourcePurpose::Logical
            | crate::command_binding::OriginalInvocationSourcePurpose::Standalone
    ) {
        let written = tcl_syntax::naming::canonical_written_command(subject.literal()?);
        let key = tcl_syntax::naming::unroot_rooted_key(&written).unwrap_or(&written);
        return (!key.is_empty()).then(|| vec![key.to_owned()]);
    }
    let lookup = tokens
        .source_binding()?
        .original_transition_command_lookup(tokens, subject.argument_index()?)?;
    let mut keys = Vec::new();
    for candidates in lookup.candidates() {
        if candidates.is_empty() {
            return None;
        }
        for slot in candidates {
            let written =
                tcl_syntax::naming::native_command_source_spelling(lookup.policy().recipe(), slot)?;
            let key = tcl_syntax::naming::unroot_rooted_key(&written)?;
            if key.is_empty() {
                return None;
            }
            if !keys.iter().any(|old| old == key) {
                keys.push(key.to_owned());
            }
        }
    }
    (!keys.is_empty()).then_some(keys)
}

/// Trace hazard for the same actual selected invocation. Native absence comes
/// from its retained token/entered/source observer owner, never the module's
/// spelling inventory. The initial Native entry trace bit is checked even when
/// that inventory is empty. Descriptor labels remain independent pure data.
#[must_use]
pub fn original_invocation_has_execution_trace(
    registry: FactView<'_>,
    metadata: InvocationMetadataContext<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
    descriptor: tcl_registry::CanonicalCommandDescriptorKey<'_>,
    traced: &std::collections::BTreeSet<String>,
) -> bool {
    let Some(purpose) = original_trace_source_purpose(registry, metadata, tokens) else {
        return true;
    };
    if purpose == crate::command_binding::OriginalInvocationSourcePurpose::AuthoredSimulation {
        return true;
    }
    let Some(selected) =
        resolved_handler_invocation_with_metadata_context(registry, Some(metadata), tokens)
    else {
        return true;
    };
    if selected.facts.descriptor_key() != descriptor {
        return true;
    }
    let Some(binding) = tokens.source_binding() else {
        return true;
    };
    if purpose == crate::command_binding::OriginalInvocationSourcePurpose::Execution {
        let Some(target) = binding
            .proved_execution_target()
            .filter(|target| target.registry_backed)
        else {
            return true;
        };
        // The resolver may also use a handler envelope. That envelope cannot
        // stand in for the original actual execution target checked here.
        if binding.proved_handler_target() != Some(target) {
            return true;
        }
        return !binding.original_unobserved_native_dispatch_for_tokens(tokens, target);
    }
    if traced.is_empty() {
        return false;
    }
    let Some(reference) = binding.evaluated_command_reference() else {
        return true;
    };
    let crate::command_binding::SourceCommandReferenceBinding::Direct {
        kind: tcl_names::command::BindingKind::Builtin,
        identity,
    } = reference.binding()
    else {
        return true;
    };
    let Some(slot) = reference.slot() else {
        return true;
    };
    if slot != identity.origin {
        return true;
    }
    let Some(key) = tcl_syntax::naming::unroot_rooted_key(slot) else {
        return true;
    };
    traced.contains(key) || traced.contains(slot) || traced.contains(descriptor.label())
}

/// A source fold can neither erase a recorded observer nor ignore an
/// observer already installed on a captured native command token.
#[must_use]
pub fn source_fold_has_execution_trace(
    registry: FactView<'_>,
    metadata: InvocationMetadataContext<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
    descriptor: tcl_registry::CanonicalCommandDescriptorKey<'_>,
    traced: &std::collections::BTreeSet<String>,
) -> bool {
    let Some(binding) = tokens.source_binding() else {
        return true;
    };
    let Some(target) = binding.proved_execution_target() else {
        return true;
    };
    binding.entered_execution_may_be_observed()
        || trace_inventory_contains(traced, descriptor.label())
        || trace_inventory_contains(traced, &target.command)
        || (target
            .identity
            .as_ref()
            .is_some_and(|identity| identity.runtime.is_some())
            && original_invocation_has_execution_trace(
                registry, metadata, tokens, descriptor, traced,
            ))
}

fn trace_inventory_contains(traced: &std::collections::BTreeSet<String>, command: &str) -> bool {
    traced.contains(command)
        || tcl_syntax::naming::unroot_rooted_key(command).is_some_and(|key| traced.contains(key))
}

/// Combine the module's trace inventory and retained call-site evidence for
/// a procedure whose source call would be erased by folding.
pub fn source_procedure_fold_has_execution_trace(
    registry: FactView<'_>,
    metadata: InvocationMetadataContext<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
    target: &crate::command_binding::SourceCommandTarget,
    module: &crate::command_binding::ir::Module,
) -> bool {
    module.has_dynamic_trace
        || tokens.source_binding().is_none_or(
            crate::command_binding::SourceInvocationBinding::entered_execution_may_be_observed,
        )
        || trace_inventory_contains(&module.traced_commands, &target.command)
        || (target
            .identity
            .as_ref()
            .is_some_and(|identity| identity.runtime.is_some())
            && original_procedure_has_execution_trace(
                registry,
                Some(metadata),
                Some(tokens),
                &target.command,
                &module.traced_commands,
            ))
}

/// The direct procedure consumer retains its actual original call receiver.
/// A future fresh source allocation requires its separate sealed absence proof;
/// constructed keys and empty spelling inventories never provide that proof.
#[must_use]
pub fn original_procedure_has_execution_trace(
    registry: FactView<'_>,
    metadata: Option<InvocationMetadataContext<'_>>,
    tokens: Option<&crate::command_binding::ir::CommandTokens>,
    callee: &str,
    traced: &std::collections::BTreeSet<String>,
) -> bool {
    let Some(metadata) = metadata.filter(|metadata| metadata.matches_registry(registry)) else {
        return true;
    };
    let Some(tokens) = tokens else {
        return true;
    };
    let Some(purpose) = original_trace_source_purpose(registry, metadata, tokens) else {
        return true;
    };
    if purpose == crate::command_binding::OriginalInvocationSourcePurpose::AuthoredSimulation {
        return true;
    }
    if matches!(
        purpose,
        crate::command_binding::OriginalInvocationSourcePurpose::Logical
            | crate::command_binding::OriginalInvocationSourcePurpose::Standalone
    ) {
        return traced.contains(callee)
            || traced.contains(tcl_syntax::naming::unroot_rooted_key(callee).unwrap_or(callee));
    }
    let Some(binding) = tokens.source_binding() else {
        return true;
    };
    let Some(target) = binding.direct_procedure_target(callee) else {
        return true;
    };
    target.command != callee
        || !(binding.original_unobserved_native_dispatch_for_tokens(tokens, target)
            || binding.original_fresh_procedure_unobserved_for_tokens(tokens, target))
}
