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

//! Original variable operands retained at their actual handler boundary.

use super::{Arc, SourceCommandBindings, SourceInvocationBinding};
use crate::variable_bindings::OriginalVariableInvocation;
use std::collections::BTreeMap;
use tcl_names::command::CommandAllocationSite;
use tcl_names::origin::SourceOriginId;

pub(super) type OriginalVariableInvocations =
    BTreeMap<CommandAllocationSite, Option<Arc<OriginalVariableInvocation>>>;

impl SourceCommandBindings {
    pub(super) fn retain_original_variable_operands(
        &mut self,
        state: &super::ModuleCommandBindings,
        offset: u32,
        operands: &OriginalVariableInvocation,
    ) {
        if !self.declared_frame_observation.keeps(&state.variable_frame) {
            return;
        }
        let Some(origin) = state.current_source_origin.as_ref() else {
            return;
        };
        self.original_variable_invocations
            .entry(CommandAllocationSite {
                source: Arc::clone(origin),
                offset,
            })
            .and_modify(|previous| {
                if previous.as_deref() != Some(operands) {
                    *previous = previous
                        .as_deref()
                        .and_then(|previous| previous.join(operands))
                        .map(Arc::new);
                }
            })
            .or_insert_with(|| Some(Arc::new(operands.clone())));
    }

    pub(super) fn attach_original_variable_operands(
        &self,
        mut binding: SourceInvocationBinding,
        origin: Option<&Arc<SourceOriginId>>,
        offset: u32,
    ) -> SourceInvocationBinding {
        binding.original_variable_operands = origin.and_then(|origin| {
            self.original_variable_invocations
                .get(&CommandAllocationSite {
                    source: Arc::clone(origin),
                    offset,
                })
                .cloned()
                .flatten()
        });
        if let Some(operands) = &binding.original_variable_operands
            && let Some(activation) = &binding.variable_context.activation
            && operands.activation().is_some_and(|own| own != activation)
        {
            binding.original_variable_operands = Some(Arc::new(operands.in_activation(activation)));
        }
        binding
    }
}

impl SourceInvocationBinding {
    #[must_use]
    pub fn original_variable_operands_for_tokens(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
    ) -> Option<&Arc<OriginalVariableInvocation>> {
        self.original_lexer_config_for_tokens(tokens)?;
        self.original_variable_operands.as_ref()
    }
}
