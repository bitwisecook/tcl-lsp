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

use std::collections::HashMap;

use super::{CompilationUnit, FunctionUnit};
use tcl_analysis::emission::{FunctionAnalysis, ModuleAnalysis};
use tcl_analysis::escape_facts::ProcEscapeSummary;
use tcl_analysis::sccp::SccpResult;
use tcl_analysis::semantic_analysis::SemanticAnalysisBundle;
use tcl_binding::command_binding::cfg::Function as CfgFunction;
use tcl_binding::command_binding::ir::{Module, ProcedureId};
use tcl_binding::command_binding::{ModuleCommandMutations, ProcBindingTrustProjection};
use tcl_binding::registry_invocation::InvocationMetadataContext;
use tcl_core_types::BodyFrameId;
use tcl_lexer::LexerConfig;
use tcl_lowering::def_use::DefUseFacts;
use tcl_lowering::ssa::{SsaFunction, ValueKey};
use tcl_model::types::TypeLattice;
use tcl_registry::facts::FactView;

impl FunctionAnalysis for FunctionUnit {
    fn name(&self) -> &str {
        &self.name
    }

    fn body_id(&self) -> Option<ProcedureId> {
        self.body_id
    }

    fn cfg(&self) -> &CfgFunction {
        &self.cfg
    }

    fn ssa(&self) -> &SsaFunction {
        &self.ssa
    }

    fn sccp(&self) -> &SccpResult {
        &self.sccp
    }

    fn def_use(&self) -> &DefUseFacts {
        &self.def_use
    }

    fn types(&self) -> &HashMap<ValueKey, TypeLattice> {
        &self.types
    }

    fn return_type(&self) -> &TypeLattice {
        &self.return_type
    }

    fn complexity_guarded(&self) -> bool {
        self.complexity_guarded
    }

    fn semantic_facts(&self) -> &SemanticAnalysisBundle {
        &self.semantic_facts
    }

    fn source_lexer_config(&self) -> LexerConfig {
        self.source_lexer_config()
    }

    fn invocation_metadata_context(
        &self,
        registry: FactView<'_>,
    ) -> Option<InvocationMetadataContext<'_>> {
        self.invocation_metadata_context(registry)
    }

    fn invocation_metadata_context_for_module(
        &self,
        registry: FactView<'_>,
        module: &Module,
    ) -> Option<InvocationMetadataContext<'_>> {
        self.invocation_metadata_context_for_module(registry, module)
    }

    fn requires_native_math_binding_validation(&self) -> bool {
        self.requires_native_math_binding_validation()
    }
}

impl ModuleAnalysis for CompilationUnit {
    fn source(&self) -> &str {
        &self.source
    }

    fn ir_module(&self) -> &Module {
        &self.ir_module
    }

    fn command_mutations(&self) -> &ModuleCommandMutations {
        &self.command_mutations
    }

    fn proc_binding_trust(&self) -> &ProcBindingTrustProjection {
        &self.caller_scope.proc_binding_trust
    }

    fn has_unmodelled_callers(&self, id: ProcedureId, expected_arity: usize) -> bool {
        self.caller_scope
            .call_sites
            .get_for_body(&self.ir_module, id)
            .is_some_and(|facts| {
                facts.opaque_caller
                    || facts
                        .arg_counts
                        .iter()
                        .any(|count| *count != expected_arity)
            })
    }

    fn top_level(&self) -> &dyn FunctionAnalysis {
        &self.top_level
    }

    fn procedure(&self, id: ProcedureId) -> Option<&dyn FunctionAnalysis> {
        self.procedures
            .get(&id)
            .map(|function| function as &dyn FunctionAnalysis)
    }

    fn procedures(&self) -> Box<dyn Iterator<Item = (ProcedureId, &dyn FunctionAnalysis)> + '_> {
        Box::new(
            self.procedures
                .iter()
                .map(|(id, function)| (*id, function as &dyn FunctionAnalysis)),
        )
    }

    fn has_methods(&self) -> bool {
        !self.methods.is_empty()
    }

    fn has_body_units(&self) -> bool {
        !self.body_units.is_empty()
    }

    fn function_for_body(&self, body: Option<ProcedureId>) -> Option<&dyn FunctionAnalysis> {
        self.function_for_body(body)
            .map(|function| function as &dyn FunctionAnalysis)
    }

    fn variable_escapes(&self, registry: FactView<'_>) -> HashMap<BodyFrameId, ProcEscapeSummary> {
        crate::var_escape::analyse_var_escape_cu_with_registry(self, true, registry)
    }
}
