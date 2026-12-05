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

//! Attempted original scalar-update syntax, before a rejected operand read.

use super::{CommandTokens, InvocationMetadataContext, LogicalStructuredInvocation};
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_registry::facts::FactView;

/// Immutable attempted syntax. This receipt proves neither a completed argv,
/// reached handler, entered frame, Native operand nor a committed store.
pub struct OriginalOperandEvaluationUpdate {
    selected: LogicalStructuredInvocation,
    hook: tcl_registry::hooks::LoweringHookId,
}

impl OriginalOperandEvaluationUpdate {
    #[must_use]
    pub fn descriptor_key(&self) -> tcl_registry::CanonicalCommandDescriptorKey<'_> {
        self.selected.descriptor_key()
    }

    #[must_use]
    pub fn lowering_hook(&self) -> tcl_registry::hooks::LoweringHookId {
        self.hook
    }
}

/// Preserve an actual update's operand plan even when an original operand read
/// fails before handler entry. Handler/body admission keeps its separate guard.
/// Only complete direct written layouts with static original write names and
/// no expression, body, frame or deferred-script grammar can issue this view.
pub fn original_operand_evaluation_update(
    registry: FactView<'_>,
    metadata: InvocationMetadataContext<'_>,
    tokens: &CommandTokens,
    bindings: &crate::command_binding::SourceCommandBindings,
) -> Option<OriginalOperandEvaluationUpdate> {
    use crate::command_binding::OriginalInvocationSourcePurpose;
    use tcl_registry::{ArgRole, BodyInterpreter, BodyKind};
    if !bindings.original_arguments_rejected_before_handler(tokens)
        || tokens
            .source_binding()?
            .original_source_advice_purpose(tokens, metadata, registry)?
            != OriginalInvocationSourcePurpose::Execution
    {
        return None;
    }
    metadata.source_analysis_input()?;
    // This existing issuer proves original syntax/direct slots only. The
    // authentic failure receipt above deliberately supplies no handler entry.
    let selected = super::logical_structured_invocation_with_metadata_context(
        registry, metadata, tokens, None,
    )?;
    let invocation = &selected.invocation;
    let facts = &invocation.facts;
    let hook = facts.lowering_hook?;
    if facts.frame_effect.is_some()
        || facts.body_execution.is_some()
        || facts.body_kind != BodyKind::Plain
        || facts.body_interpreter != BodyInterpreter::Current
        || !facts.deferred_script_argument_indices()?.is_empty()
        || selected
            .written_roles()
            .iter()
            .any(|(_, role)| matches!(role, ArgRole::Body | ArgRole::Expr | ArgRole::CommandPrefix))
    {
        return None;
    }
    let dialect = invocation.dialect?;
    let mut writes = 0usize;
    for (argument, role) in selected.written_roles() {
        if role != ArgRole::VarWrite {
            continue;
        }
        let word = tokens.words().get(argument.checked_add(1)?)?;
        if !matches!(
            super::effective_invocation_word(
                word,
                dialect.lexer_grammar.escapes,
                dialect.word_values,
            ),
            super::EffectiveInvocationWord::Literal(_)
        ) {
            return None;
        }
        writes = writes.checked_add(1)?;
    }
    (writes != 0).then_some(OriginalOperandEvaluationUpdate { selected, hook })
}
