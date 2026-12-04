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

//! Conditional source write-name metadata, independent of executed stores.

use super::declaration_assistance::DeclarationVariableReceiver;
use super::{
    CommandTokens, RegistryInvocationResolution, RegistryInvocationShape,
    catalogue_invocation_assistance,
};
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_registry::facts::FactView;

/// Actual hosted Registry roles remain readonly source advice. Expansion
/// withdraws direct written ordinals; alias/destruction roles stay separate.
pub(crate) fn vendor_variable_write_advice(
    shape: &super::VendorRegistryInvocationShape,
) -> Option<Vec<DeclarationVariableReceiver>> {
    if !shape.roles_complete()
        || shape
            .original_words()
            .iter()
            .any(|word| word.group().expand)
    {
        return None;
    }
    if shape.possible_traits().intersects(
        tcl_registry::Traits::CREATES_SCOPE_ALIAS | tcl_registry::Traits::DESTROYS_VARIABLE,
    ) {
        return Some(Vec::new());
    }
    let mut result = Vec::new();
    for &(index, role) in shape.roles() {
        if role != tcl_registry::ArgRole::VarWrite {
            continue;
        }
        let argument = shape.argument_offset().checked_add(usize::from(index))?;
        shape.original_words().get(argument.checked_add(1)?)?;
        let Some(form) = shape.possible_variable_receiver_operand_form(argument) else {
            continue;
        };
        if form != tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined {
            continue;
        }
        let selected = DeclarationVariableReceiver { argument, form };
        if !result.contains(&selected) {
            result.push(selected);
        }
    }
    Some(result)
}

/// Logical source roles select written receiver geometry independently of Native metadata.
/// Complete source/context/schema and operand correspondence remain mandatory.
pub(crate) fn logical_source_variable_write_advice(
    source: &str,
    analysis: &dyn crate::command_binding::BodyReport,
    tokens: &CommandTokens,
) -> Option<Vec<DeclarationVariableReceiver>> {
    let input = analysis.resolved_input()?;
    if !analysis.allows_lexical_declaration_advice() || !input.has_logical_source_name_context() {
        return None;
    }
    let words =
        super::source_structure::original_registry_words_for_tokens(source, analysis, tokens)?;
    let super::source_structure::OriginalRegistrySource::SourceTransitions(advice) = words.source()
    else {
        return None;
    };
    (advice.logical_source_input() == Some(input)).then_some(())?;
    words.with_source_schema(input.borrowed_context_registry(), |schema| {
        let (roles, complete) = schema.authored_source_argument_roles();
        if !complete {
            return None;
        }
        if schema.semantics.traits.intersects(
            tcl_registry::Traits::CREATES_SCOPE_ALIAS | tcl_registry::Traits::DESTROYS_VARIABLE,
        ) {
            return Some(Vec::new());
        }
        let mut result = Vec::new();
        for (index, role) in roles {
            if role != tcl_registry::ArgRole::VarWrite {
                continue;
            }
            let effective = schema
                .semantics
                .argument_offset
                .checked_add(usize::from(index))?;
            let Some(form) = schema.authored_source_variable_receiver_operand_form(effective)
            else {
                continue;
            };
            if form != tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined {
                continue;
            }
            let Some(super::InvocationWordOrigin::Written(written)) =
                words.origins().get(effective.checked_add(1)?)
            else {
                continue;
            };
            let original = words.operands().get(effective)?.as_ref()?.word()?;
            if original.group().expand {
                continue;
            }
            let argument = written.checked_sub(1)?;
            let selected = DeclarationVariableReceiver { argument, form };
            if !result.contains(&selected) {
                result.push(selected);
            }
        }
        Some(result)
    })?
}

/// Retained candidates supply only conditional source cards. Unknown execution
/// remains unknown; unanimous known shapes cannot close its residual. A
/// captured/expanded argument cannot manufacture a written name position.
pub(crate) fn original_variable_write_advice<'a>(
    registry: FactView<'_>,
    context: impl Into<super::InvocationMetadataContext<'a>>,
    tokens: &CommandTokens,
) -> Option<Vec<DeclarationVariableReceiver>> {
    let context = context.into();
    if !context.matches_registry(registry) {
        return None;
    }
    if let Some(catalogue) = catalogue_invocation_assistance(registry, context, tokens) {
        return write_arguments(registry, context, tokens, &catalogue.shape);
    }
    let assistance = super::registry_invocation_assistance_with_metadata_context(
        registry,
        Some(context),
        tokens,
    )?;
    let mut agreed = None;
    for candidate in &assistance.candidates {
        let selected = write_arguments(registry, context, tokens, candidate)?;
        if agreed
            .as_ref()
            .is_some_and(|previous| previous != &selected)
        {
            return None;
        }
        agreed = Some(selected);
    }
    agreed
}

fn write_arguments(
    registry: FactView<'_>,
    context: super::InvocationMetadataContext<'_>,
    tokens: &CommandTokens,
    shape: &RegistryInvocationShape,
) -> Option<Vec<DeclarationVariableReceiver>> {
    let binding = tokens.source_binding()?;
    let RegistryInvocationResolution::Resolved(facts) =
        super::resolve_effective_tokens_with_metadata_context(
            registry,
            Some(context),
            tokens,
            &shape.effective,
            binding.variable_context.invocation_dialect,
        )
        .ok()?
    else {
        return None;
    };
    if !facts.arg_roles_complete {
        return None;
    }
    if facts.traits.intersects(
        tcl_registry::Traits::CREATES_SCOPE_ALIAS | tcl_registry::Traits::DESTROYS_VARIABLE,
    ) {
        return Some(Vec::new());
    }
    let mut result = Vec::new();
    for &(index, role) in &facts.arg_roles {
        if role != tcl_registry::ArgRole::VarWrite {
            continue;
        }
        let effective = facts.argument_offset.checked_add(usize::from(index))?;
        let Some(form) = facts.variable_receiver_operand_form(effective) else {
            continue;
        };
        let Some(argument) = shape.effective.written_argument(effective) else {
            continue;
        };
        if form != tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined {
            continue;
        }
        let selected = DeclarationVariableReceiver { argument, form };
        if !result.contains(&selected) {
            result.push(selected);
        }
    }
    Some(result)
}
