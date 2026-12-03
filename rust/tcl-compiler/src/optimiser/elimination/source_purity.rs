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

//! Original substitution purity, separate from evaluation and edit permission.

use super::{EffectCtx, PurityCtx};
use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir_facts::CommandTokensBinding;

pub(super) fn substitutions_are_pure(effect: EffectCtx<'_>) -> bool {
    let purity = effect.purity;
    let (Some(registry), Some(metadata), Some(tokens)) =
        (purity.registry, purity.metadata, effect.source_tokens)
    else {
        return false;
    };
    if !metadata.matches_registry(registry) {
        return false;
    }
    let Some(binding) = tokens.source_binding() else {
        return false;
    };
    let Some(config) = binding.original_lexer_config_for_tokens(tokens) else {
        return false;
    };
    if config.normalized() != purity.config.normalized() {
        return false;
    }
    // Expression operands can contain protected substitutions beyond the
    // lexical word walk. Purity needs the complete selected source inventory.
    let Some(calls) = crate::word_subst::checked_original_lifted_calls_with_metadata_context(
        tokens, config, registry, metadata,
    ) else {
        return false;
    };
    !calls.is_empty()
        && calls.iter().all(|call| {
            let Some(nested) = call.tokens.as_ref() else {
                return false;
            };
            match crate::registry_invocation::original_substitution_purity_with_metadata_context(
                registry, metadata, nested,
            ) {
                Some(pure) => pure,
                None => logical_procedure_is_pure(nested, purity),
            }
        })
}

fn logical_procedure_is_pure(tokens: &CommandTokens, purity: PurityCtx<'_>) -> bool {
    let (Some(metadata), Some(module), Some(registry)) =
        (purity.metadata, purity.module, purity.registry)
    else {
        return false;
    };
    if tokens
        .source_binding()
        .and_then(|binding| binding.original_invocation_source_purpose(tokens, metadata, registry))
        != Some(crate::command_binding::OriginalInvocationSourcePurpose::Logical)
    {
        return false;
    }
    let Some(calls) = crate::registry_invocation::original_logical_procedure_calls_for_module(
        tokens, module, registry,
    ) else {
        return false;
    };
    !calls.is_empty()
        && calls.iter().all(|call| {
            let name = &call.procedure().qualified_name;
            // The source module keeps the first declaration when a later
            // declaration replaces it. A name-keyed summary cannot select
            // which declaration it describes across that lifecycle barrier.
            !module.redefined_procedures.contains(name)
                && purity.interproc_pure.contains(&call.id())
        })
}
