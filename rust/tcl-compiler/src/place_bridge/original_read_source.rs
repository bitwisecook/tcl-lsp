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

//! Original argv source geometry, separate from physical invocation reads.

use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::registry_invocation::{InvocationMetadataContext, OwnedInvocationMetadataContext};
use crate::word_subst::LiftedCall;
use tcl_registry::facts::FactView;

#[derive(Clone, Copy)]
pub(crate) enum ArgumentReadInput<'a> {
    Standalone,
    Supplied(Option<InvocationMetadataContext<'a>>),
}

impl<'a> ArgumentReadInput<'a> {
    pub(crate) fn for_owner(
        owner: &'a OwnedInvocationMetadataContext,
        registry: FactView<'_>,
    ) -> Self {
        if owner.is_standalone() {
            Self::Standalone
        } else {
            Self::Supplied(
                owner
                    .metadata_context(registry)
                    .and_then(crate::registry_invocation::InvocationMetadataSelection::context),
            )
        }
    }

    pub(crate) fn metadata(self, registry: FactView<'_>) -> Option<InvocationMetadataContext<'a>> {
        match self {
            Self::Standalone => registry
                .profile()
                .map(tcl_registry::model::semantic::SemanticContext::for_profile)
                .map(Into::into),
            Self::Supplied(metadata) => metadata,
        }
    }
}

/// These producer markers operate on already evaluated values or separate
/// effects. They never substitute the original vector again.
pub(crate) fn evaluates_arguments(tokens: &CommandTokens) -> bool {
    crate::command_binding::original_name_value::OriginalWordSourcePurpose::ArgumentEvaluation
        .accepts(tokens)
}

/// None means missing/incompatible source ownership or an incomplete walk.
/// Some(empty) means complete absence, including a non-evaluating phase.
pub(crate) fn argument_calls(
    tokens: &CommandTokens,
    registry: FactView<'_>,
    input: ArgumentReadInput<'_>,
) -> Option<Vec<LiftedCall>> {
    if !evaluates_arguments(tokens) {
        return Some(Vec::new());
    }
    match input {
        ArgumentReadInput::Standalone => {
            let config = tokens
                .source_binding()
                .and_then(|binding| binding.original_argument_lexer_config(tokens))
                .unwrap_or_else(|| super::invocation_read_grammar(tokens, registry));
            crate::word_subst::checked_argument_lifted_calls(tokens, config)
        }
        ArgumentReadInput::Supplied(Some(metadata)) if metadata.is_standalone() => {
            argument_calls(tokens, registry, ArgumentReadInput::Standalone)
        }
        ArgumentReadInput::Supplied(Some(metadata)) => {
            crate::word_subst::checked_original_argument_lifted_calls(tokens, registry, metadata)
        }
        ArgumentReadInput::Supplied(None) => None,
    }
}
