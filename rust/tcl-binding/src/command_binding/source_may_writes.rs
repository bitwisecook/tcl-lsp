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

//! Original source MAY effects at the actual emitted call.

use crate::command_binding::ir::{CommandTokens, Module, ProcedureId, Statement};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::signature_scan::variable_symbol::SignatureSourceVariableOccurrence;

#[derive(Debug, Clone, PartialEq)]
pub struct OriginalSourceCallMayWrites {
    source: std::sync::Arc<tcl_names::origin::SourceOriginId>,
    input: tcl_model::input::ResolvedAnalysisInput,
    original: CommandTokens,
    emitted: Statement,
    bodies: Vec<ProcedureId>,
    writes: Vec<SignatureSourceVariableOccurrence>,
}

impl OriginalSourceCallMayWrites {
    #[must_use]
    pub fn for_emission(
        module: &Module,
        registry: tcl_registry::facts::FactView<'_>,
        original: &CommandTokens,
        emitted: &Statement,
        bodies: Vec<ProcedureId>,
        writes: Vec<SignatureSourceVariableOccurrence>,
    ) -> Option<Self> {
        let input = module.source_metadata_input.as_ref()?;
        input.has_logical_source_name_context().then_some(())?;
        if module.has_dynamic_trace
            || !module.traced_commands.is_empty()
            || module.has_dynamic_variable_trace
            || !module.traced_variables.is_empty()
        {
            return None;
        }
        let binding = original.source_binding()?;
        let metadata =
            binding.original_invocation_metadata_for_module(original, module, registry)?;
        (binding.original_invocation_source_purpose(original, metadata, registry)?
            == crate::command_binding::OriginalInvocationSourcePurpose::Logical)
            .then_some(())?;
        let Statement::Call {
            tokens: Some(tokens),
            defs,
            foreach_groups: None,
            ..
        } = emitted
        else {
            return None;
        };
        if tokens != original
            || original.synthetic.is_some()
            || bodies.iter().any(|body| !module.procedure_ids.owns(*body))
            || writes
                .iter()
                .any(|place| !place.matches_logical_source(&module.source, input))
        {
            return None;
        }
        for place in &writes {
            let report = place.symbol().checked_c_namespace_key()?;
            let mut emitted_names = std::collections::BTreeSet::new();
            super::trace_registrations::insert_outer_name(&mut emitted_names, &report);
            if emitted_names.iter().any(|name| !defs.contains(name)) {
                return None;
            }
        }
        Some(Self {
            source: std::sync::Arc::clone(&binding.invocation_site()?.source),
            input: input.clone(),
            original: original.clone(),
            emitted: emitted.clone(),
            bodies,
            writes,
        })
    }

    #[must_use]
    pub fn site_key(&self) -> (usize, u32) {
        (
            std::sync::Arc::as_ptr(&self.source) as usize,
            self.original
                .source_binding()
                .and_then(|binding| binding.invocation_site())
                .expect("retained original site")
                .offset,
        )
    }

    #[must_use]
    pub fn matches_statement(
        &self,
        statement: &Statement,
        metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let Some(metadata) = metadata.filter(|metadata| {
            metadata.source_analysis_input() == Some(&self.input)
                && metadata.matches_registry(registry)
        }) else {
            return false;
        };
        let Some(tokens) = statement.tokens() else {
            return false;
        };
        let Some(binding) = tokens.source_binding() else {
            return false;
        };
        statement == &self.emitted
            && binding
                .invocation_site()
                .is_some_and(|site| std::sync::Arc::ptr_eq(&site.source, &self.source))
            && binding.original_invocation_source_purpose(tokens, metadata, registry)
                == Some(crate::command_binding::OriginalInvocationSourcePurpose::Logical)
    }

    #[must_use]
    pub fn matches_source_statement(
        &self,
        statement: &Statement,
        input: Option<&tcl_model::input::ResolvedAnalysisInput>,
    ) -> bool {
        input == Some(&self.input)
            && statement == &self.emitted
            && statement
                .tokens()
                .and_then(|tokens| tokens.source_binding())
                .and_then(|binding| binding.invocation_site())
                .is_some_and(|site| std::sync::Arc::ptr_eq(&site.source, &self.source))
    }

    #[must_use]
    pub fn same_owner(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.source, &other.source) && self == other
    }

    #[must_use]
    pub fn writes(&self) -> &[SignatureSourceVariableOccurrence] {
        &self.writes
    }
}
