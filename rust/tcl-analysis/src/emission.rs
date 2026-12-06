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

//! Retained input to the native planner and WASM emitter.

use std::collections::HashMap;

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

use crate::escape_facts::ProcEscapeSummary;
use crate::sccp::SccpResult;
use crate::semantic_analysis::SemanticAnalysisBundle;

/// Analysis of a single function available to code emission.
///
/// Implementations supply the CFG, SSA and facts from the same analysis.
/// Metadata access must check the retained source owner against the request.
pub trait FunctionAnalysis {
    /// Qualified display name.
    fn name(&self) -> &str;

    /// Retained ID for a procedure or other nested body.
    fn body_id(&self) -> Option<ProcedureId>;

    /// Control-flow graph including its retained source bindings.
    fn cfg(&self) -> &CfgFunction;

    /// SSA corresponding to the control-flow graph.
    fn ssa(&self) -> &SsaFunction;

    /// Constants and executable blocks computed for this function.
    fn sccp(&self) -> &SccpResult;

    /// Def-use facts for the current SSA storage keys.
    fn def_use(&self) -> &DefUseFacts;

    /// Types inferred for each SSA definition.
    fn types(&self) -> &HashMap<ValueKey, TypeLattice>;

    /// Inferred return type.
    fn return_type(&self) -> &TypeLattice;

    /// Whether the analysis declined a function over the complexity ceiling.
    fn complexity_guarded(&self) -> bool;

    /// Executable semantic analysis and its availability.
    fn semantic_facts(&self) -> &SemanticAnalysisBundle;

    /// Exact lexer configuration used to analyse the source.
    fn source_lexer_config(&self) -> LexerConfig;

    /// Metadata retained for this function and registry.
    fn invocation_metadata_context(
        &self,
        registry: FactView<'_>,
    ) -> Option<InvocationMetadataContext<'_>>;

    /// Metadata available when the function and module have the same source owner.
    fn invocation_metadata_context_for_module(
        &self,
        registry: FactView<'_>,
        module: &Module,
    ) -> Option<InvocationMetadataContext<'_>>;

    /// Whether using the analysis constants requires checking implicit math bindings.
    fn requires_native_math_binding_validation(&self) -> bool;
}

/// Lowered module and its finished analysis, without a dependency on unit construction.
///
/// All answers describe the same lowered module. Body lookups must validate
/// both the module's issuer and the function's retained identity.
pub trait ModuleAnalysis {
    /// Original source text.
    fn source(&self) -> &str;

    /// Lowered module carrying source identity and bindings.
    fn ir_module(&self) -> &Module;

    /// Whole-module command trust from the binding summary.
    fn command_mutations(&self) -> &ModuleCommandMutations;

    /// Declaration identity trust, used alongside flow-sensitive site bindings.
    fn proc_binding_trust(&self) -> &ProcBindingTrustProjection;

    /// Whether a procedure has an opaque caller or a caller with a different arity.
    fn has_unmodelled_callers(&self, id: ProcedureId, expected_arity: usize) -> bool;

    /// Top-level analysis.
    fn top_level(&self) -> &dyn FunctionAnalysis;

    /// The stored procedure analysis, before any body ownership validation.
    fn procedure(&self, id: ProcedureId) -> Option<&dyn FunctionAnalysis>;

    /// Stored procedure analyses with their keys.
    fn procedures(&self) -> Box<dyn Iterator<Item = (ProcedureId, &dyn FunctionAnalysis)> + '_>;

    /// Whether the module contains analysed method bodies.
    fn has_methods(&self) -> bool;

    /// Whether the module contains analysed selected-namespace or anonymous bodies.
    fn has_body_units(&self) -> bool;

    /// Select a function only when its module-issued identity agrees with its store.
    fn function_for_body(&self, body: Option<ProcedureId>) -> Option<&dyn FunctionAnalysis>;

    /// Flow-sensitive escape and local-slot facts using the selected registry.
    fn variable_escapes(&self, registry: FactView<'_>) -> HashMap<BodyFrameId, ProcEscapeSummary>;
}
