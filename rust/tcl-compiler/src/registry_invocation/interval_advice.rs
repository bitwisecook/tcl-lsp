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

//! Original source increment layout for conditional numeric diagnostics.

use super::{CommandTokens, EffectiveInvocationWord, InvocationWordOrigin};
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_registry::facts::FactView;

#[derive(PartialEq, Eq)]
pub(crate) struct DeclarationIncrementAdvice {
    pub(crate) operand: tcl_source::words::WordExpr,
    pub(crate) amount: Option<String>,
}

/// Original candidates must select the same increment and written variable
/// operand. This preserves unknown runtime dispatch and conversion callbacks.
pub(crate) fn declaration_increment_advice(
    registry: FactView<'_>,
    tokens: &CommandTokens,
) -> Option<DeclarationIncrementAdvice> {
    let binding = tokens.source_binding()?;
    let source = binding.declaration_source_operand_layout_advice(registry, tokens)?;
    source.with_conditional_registry_facts(registry, tokens, |facts, effective, values| {
        if facts.operation
            != tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Incr,
            )
            || !facts.arg_roles_complete
            || facts.argument_offset != 0
            || !(2..=3).contains(&values.len())
        {
            return None;
        }
        let InvocationWordOrigin::Written(index) = *effective.origins.get(1)? else {
            return None;
        };
        let operand = tokens.words().get(index)?.clone();
        binding.declaration_source_variable_operand_advice(registry, tokens, &operand)?;
        let amount = if values.len() == 2 {
            None
        } else {
            let EffectiveInvocationWord::Literal(value) = values.get(2)? else {
                return None;
            };
            Some(value.clone())
        };
        Some(DeclarationIncrementAdvice { operand, amount })
    })
}
