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

//! Current authored-body syntax for conditional taint diagnostics only.

use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::OriginalAuthoredSourceBodyScope;
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_registry::facts::FactView;

#[derive(Clone, Copy)]
pub(super) struct AuthoredBodyTaintContext<'a> {
    unit: &'a CompilationUnit,
    function: &'a FunctionUnit,
}

impl<'a> AuthoredBodyTaintContext<'a> {
    pub(super) fn capture(
        unit: &'a CompilationUnit,
        function: &'a FunctionUnit,
        registry: FactView<'_>,
    ) -> Option<Self> {
        let body = function.body_id?;
        if !crate::ssa_source_view::current_authored_analysis_function(unit, function, registry)
            || !function.has_original_semantic_value_owner()
            || !function.ssa.has_current_source_cfg_topology(&function.cfg)
        {
            return None;
        }
        let result = Self { unit, function };
        let procedure = unit.original_procedure_for_body(body)?;
        let card = unit
            .ir_module
            .facts
            .original_authored_declaration_body_units
            .get(&body)?;
        if !card.matches_procedure(&unit.ir_module, procedure)
            || !result.matches_original_graph(registry)
        {
            return None;
        }
        Some(result)
    }

    fn matches_original_graph(self, registry: FactView<'_>) -> bool {
        let Some(points) = self.function.ssa.point_contexts.as_ref() else {
            return false;
        };
        if self.function.ssa.blocks.len() != self.function.cfg.blocks.len()
            || self.function.ssa.blocks.iter().any(|(block, ssa)| {
                self.function.cfg.blocks.get(block).is_none_or(|cfg| {
                    ssa.statements.len() != cfg.statements.len()
                        || ssa
                            .statements
                            .iter()
                            .zip(&cfg.statements)
                            .any(|(ssa, cfg)| &ssa.statement != cfg)
                })
            })
        {
            return false;
        }
        let inventory = points.source_token_inventory();
        if self.function.cfg.blocks.iter().any(|(&block, cfg)| {
            cfg.statements.iter().enumerate().any(|(index, statement)| {
                statement.synthetic_marker().is_none() && !inventory.contains_key(&(block, index))
            })
        }) {
            return false;
        }
        !inventory.is_empty()
            && inventory.iter().all(|(&(block, index), tokens)| {
                self.function.cfg.source_input_tokens_at(block, index) == Some(tokens)
                    && self.scope_for_tokens(tokens, registry).is_some()
            })
    }

    pub(super) fn scope_for_tokens<'b>(
        &'b self,
        tokens: &'b CommandTokens,
        registry: FactView<'_>,
    ) -> Option<&'b OriginalAuthoredSourceBodyScope> {
        let body = self.function.body_id?;
        let module = &self.unit.ir_module;
        let retained = module.facts.retained_source_bindings.as_deref()?;
        retained
            .owns_original_analysis_attachment(tokens)
            .then_some(())?;
        let binding = tokens.source_binding()?;
        if tokens.synthetic.is_some()
            || !tokens.original_words_match_argv_text()
            || binding.has_original_native_source_command()
            || binding.has_original_logical_source_advice()
        {
            return None;
        }
        let scope = if binding.has_original_source_layout_owner() {
            binding.original_authored_scalar_body_scope(tokens, registry)?
        } else {
            binding.original_authored_source_body_scope_for_name_roles(tokens, registry)?
        };
        if !scope.matches_module(module)
            || !module
                .facts
                .original_authored_declaration_body_units
                .get(&body)?
                .owns_original_source_scope(scope)
        {
            return None;
        }
        scope.original_words(tokens, registry)?;
        Some(scope)
    }

    pub(super) fn has_formal(self, ssa: &tcl_lowering::ssa::SsaFunction, name: &str) -> bool {
        if !std::ptr::eq(ssa, &raw const self.function.ssa) {
            return false;
        }
        self.function.body_id.is_some_and(|body| {
            self.unit
                .ir_module
                .facts
                .original_authored_declaration_body_units
                .get(&body)
                .is_some_and(|card| card.parameter_names().any(|formal| formal == name))
        })
    }
    pub(super) fn formals(
        self,
    ) -> Option<tcl_binding::registry_invocation::AuthoredProcedureFormalTopology> {
        let body = self.function.body_id?;
        let module = &self.unit.ir_module;
        module
            .facts
            .original_authored_declaration_body_units
            .get(&body)?
            .original_taint_formals(module, self.unit.original_procedure_for_body(body)?)
    }

    pub(super) fn sink_invocation(
        &self,
        tokens: &CommandTokens,
        registry: FactView<'_>,
    ) -> Option<tcl_binding::registry_invocation::AuthoredSourceTaintInvocation> {
        let scope = self.scope_for_tokens(tokens, registry)?;
        tcl_binding::registry_invocation::AuthoredSourceTaintInvocation::capture_authored_body(
            tokens, scope, registry,
        )
    }
}
