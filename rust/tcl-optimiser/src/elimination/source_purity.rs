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
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::{
    InvocationMetadataContext, original_substitution_purity_with_metadata_context,
    original_substitution_states_no_write,
};
use tcl_registry::facts::FactView;

pub(super) fn substitutions_are_pure(effect: EffectCtx<'_>) -> bool {
    every_substitution(effect, |registry, metadata, nested| {
        original_substitution_purity_with_metadata_context(registry, metadata, nested)
    })
}

/// Whether no substitution writes anything, by what each command states of
/// itself. Enough to drop a condition whose value is decided, not a value that
/// is still unknown.
pub(super) fn substitutions_write_nothing(effect: EffectCtx<'_>) -> bool {
    every_substitution(effect, |registry, metadata, nested| {
        let pure = original_substitution_purity_with_metadata_context(registry, metadata, nested)?;
        Some(
            pure || original_substitution_states_no_write(registry, metadata, nested)
                .unwrap_or(false),
        )
    })
}

fn every_substitution(
    effect: EffectCtx<'_>,
    registered: impl Fn(FactView<'_>, InvocationMetadataContext<'_>, &CommandTokens) -> Option<bool>,
) -> bool {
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
    let Some(calls) = tcl_binding::word_subst::checked_original_lifted_calls_with_metadata_context(
        tokens, config, registry, metadata,
    ) else {
        return false;
    };
    !calls.is_empty()
        && calls.iter().all(|call| {
            let Some(nested) = call.tokens.as_ref() else {
                return false;
            };
            match registered(registry, metadata, nested) {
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
        != Some(tcl_binding::native::OriginalInvocationSourcePurpose::Logical)
    {
        return false;
    }
    let Some(calls) =
        tcl_binding::native::original_logical_procedure_calls_for_module(tokens, module, registry)
    else {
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
