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

//! Conditional lexical name ownership in one retained original body world.

use super::declaration_layout::DeclarationLayoutObservation;

impl DeclarationLayoutObservation {
    /// Possible names from this exact body's source, grammar and lookup
    /// horizon. Missing supplied metadata, unknown source worlds and opaque
    /// command/body residuals cannot supply a complete negative answer.
    /// Standalone compatibility remains an explicit retained owner; neither
    /// path supplies an entered script, installed alias or current frame.
    pub(super) fn source_body_name_ownership(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        purpose: crate::script_binds::Ownership,
    ) -> Option<crate::ir_helpers::VariableWriteEffects> {
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        let source = self.entry.source();
        let state = &self.snapshot.state;
        if state.baseline.registry_snapshot != Some(registry.snapshot().semantic_key())
            || state.current_source_origin.as_ref() != Some(&source.origin)
            || state.has_opaque_domain()
            || !state.command_observers.is_quiet()
            || state.source_step_observed()
        {
            return None;
        }
        let owner = &state.baseline.metadata_context;
        let metadata = if let Some(input) = owner.source_analysis_input() {
            let original = input.lexer_config();
            if self.config.normalized() != original.normalized()
                && self.config.normalized() != original.nested().normalized()
            {
                return None;
            }
            // Source-instance ownership justifies the nested grammar projection;
            // it never relabels the full input or donates a physical frame.
            owner.metadata_context_for_source(registry, original, Some(input.unit_profile()))?
        } else {
            owner.metadata_context_for_source(registry, self.config, registry.profile())?
        };
        Some(
            crate::ir_helpers::script_value_name_ownership_with_metadata_context(
                source.text.try_text().ok()?,
                registry,
                state,
                &crate::command_binding::ir::ExecutionNamespace::SourceContext(
                    self.namespace.clone(),
                ),
                metadata,
                self.config,
                purpose,
            ),
        )
    }
}
