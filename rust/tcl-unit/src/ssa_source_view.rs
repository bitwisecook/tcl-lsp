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

//! The original-source selectors over a built compilation unit: the queries
//! that select an analysis or source definition, or a read, of a unit's SSA by
//! its exact document extent. They read [`CompilationUnit`] and
//! [`FunctionUnit`](crate::compilation_unit::FunctionUnit), so they sit with
//! the unit rather than with SSA construction in `tcl-lowering`.

use crate::compilation_unit::CompilationUnit;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_lowering::ssa::{SsaSourceView, Symbol};
use tcl_registry::facts::FactView;

mod analysis_definitions;
mod source_selectors;

pub(crate) use analysis_definitions::current_authored_analysis_function;
pub use analysis_definitions::{
    OriginalAnalysisSsaDefinition, OriginalAnalysisSsaWords, original_analysis_definition_at_unit,
    original_analysis_words_for_statement,
};
pub use source_selectors::{
    OriginalSourceSsaDefinition, OriginalSourceSsaRead, original_source_definition_at_unit,
    original_source_read_at_unit,
};

/// One conditional source definition in its current actual declared body.
/// Its authored SSA slot supplies no physical cell, successful store or edit permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceSsaDefinitionName {
    span: tcl_lexer::Span,
    input: tcl_binding::signature_scan::scope::SignatureSourceNameInput,
    body: tcl_binding::command_binding::ir::ProcedureId,
}

impl OriginalSourceSsaDefinitionName {
    /// Complete original written variable operand extent in the document.
    #[must_use]
    pub const fn span(&self) -> tcl_lexer::Span {
        self.span
    }
    /// Genuine original operand under the retained Native source policy.
    #[must_use]
    pub fn original_name_input(
        &self,
    ) -> &tcl_binding::signature_scan::scope::SignatureSourceNameInput {
        &self.input
    }
    /// Current issued body whose conditional source owns this occurrence.
    #[must_use]
    pub const fn body_id(&self) -> tcl_binding::command_binding::ir::ProcedureId {
        self.body
    }
}

/// The unit-reading source queries of an [`SsaSourceView`].
pub trait UnitSourceView {
    /// Readonly definition geometry from the actual Native source body/schema.
    /// This separate source projection cannot replace a physical definition query.
    #[must_use]
    fn original_source_definition_for_body(
        self,
        symbol: Symbol,
        unit: &CompilationUnit,
        body: tcl_binding::command_binding::ir::ProcedureId,
        registry: FactView<'_>,
    ) -> Option<OriginalSourceSsaDefinitionName>;
}

impl UnitSourceView for SsaSourceView<'_> {
    fn original_source_definition_for_body(
        self,
        symbol: Symbol,
        unit: &CompilationUnit,
        body: tcl_binding::command_binding::ir::ProcedureId,
        registry: FactView<'_>,
    ) -> Option<OriginalSourceSsaDefinitionName> {
        let function = unit.function_for_body(Some(body))?;
        if !std::ptr::eq(self.function(), std::ptr::from_ref(&function.ssa)) {
            return None;
        }
        let module = &unit.ir_module;
        let card = module
            .facts
            .original_native_declaration_body_units
            .get(&body)?;
        let procedure = module.body_units.get(&body)?;
        if !card.matches_procedure(module, procedure) {
            return None;
        }
        let input = module.source_metadata_input.as_ref()?;
        let metadata = function.invocation_metadata_context_for_module(registry, module)?;
        let function_input = metadata.source_analysis_input()?;
        if (function_input != input && function_input != &input.for_nested_source())
            || function.source_lexer_config().nested().normalized()
                != input.lexer_config().nested().normalized()
        {
            return None;
        }
        let (block, index) = self.point()?;
        let statement = self.function().blocks.get(&block)?.statements.get(index)?;
        if !statement.defs.contains_key(&symbol) || statement.may_defs.contains(&symbol) {
            return None;
        }
        let slot = self.function().cell_key(symbol)?.authored_spelling()?;
        let mut tokens = self.source_tokens()?.clone();
        tcl_ir::rebase::rebase_command_tokens(&mut tokens, function.base_offset);
        let binding = tokens.source_binding()?;
        if !binding.original_native_source_owner_for_body(&tokens, module, body, registry) {
            return None;
        }
        let words = binding.original_native_source_words(&tokens, input, registry)?;
        let mut found = None;
        for (argument, role) in words.written_argument_roles() {
            if role != tcl_registry::ArgRole::VarWrite {
                continue;
            }
            let operand = words.operands().get(argument)?.as_ref()?;
            let name = operand.input()?;
            let selected = name.policy().recipe().combined_variable_input(name.bytes());
            if selected.element().is_some()
                || selected.root().qualification()
                    != tcl_syntax::naming::NativeNameQualification::Unqualified
                || selected.root().selected() != slot.as_bytes()
            {
                continue;
            }
            let current = (operand.span(), name.clone());
            if found.as_ref().is_some_and(|previous| previous != &current) {
                return None;
            }
            found = Some(current);
        }
        let (span, input) = found?;
        Some(OriginalSourceSsaDefinitionName { span, input, body })
    }
}
