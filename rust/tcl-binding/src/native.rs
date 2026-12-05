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

//! The binding facts the compiler crates above read: native admission and
//! compiled-command metadata, the compiled preflight, mutation scans, and the
//! source procedure-call and word-data queries over a finished report.

pub use crate::command_binding::ResolvedCommandTarget;
pub use crate::command_binding::argument_slots::original_procedure_argument_slots;
pub use crate::command_binding::compiled_preflight::ordered_locals::{
    SourceCompilerFormalOwner, SourceCompilerLocalInventory,
};
pub use crate::command_binding::compiler_inventory::SourceCompilerInvocation;
pub use crate::command_binding::formal_topology::{OriginalFormalTopology, ReachedProcedureCall};
pub use crate::command_binding::mutation_summary::scan_module_command_mutations_with_bindings;
pub use crate::command_binding::origin_inventory::OriginalInvocationSourcePurpose;
pub use crate::command_binding::retained_body_inventory::RetainedSourceBodyInventory;
pub use crate::command_binding::shared_inventory::SharedSourceInventory;
pub use crate::command_binding::source_analysis_entry::SourceDeclaredCommandContracts;
pub use crate::registry_invocation::host_structure_observer::HostStructureTraceGuard;
pub use crate::registry_invocation::host_structure_observer::begin_host_structure_trace;
pub use crate::registry_invocation::metadata_context::InvocationMetadataSelection;
pub use crate::registry_invocation::native_compilation::NativeCompilationDependency;
pub use crate::registry_invocation::native_compilation::compiled_namespace_context;
pub use crate::registry_invocation::native_compilation::native_compilation_dependency;
pub use crate::registry_invocation::native_compilation_source::OriginalSourceCommandProjection;
pub use crate::registry_invocation::original_procedure_call::OriginalAuthoredBodyProcedureCalls;
pub use crate::registry_invocation::original_procedure_call::OriginalProcedureMayDependencies;
pub use crate::registry_invocation::original_procedure_call::OriginalSourceProcedureCall;
pub use crate::registry_invocation::original_procedure_call::original_authored_body_procedure_calls_for_module;
pub use crate::registry_invocation::original_procedure_call::original_authored_procedure_calls_for_module;
pub use crate::registry_invocation::original_procedure_call::original_logical_procedure_calls_for_module;
pub use crate::registry_invocation::original_procedure_call::original_logical_procedure_may_dependencies_for_module;
pub use crate::registry_invocation::original_procedure_call::original_procedure_formal_count_shape;
pub use crate::registry_invocation::original_procedure_call::original_procedure_may_dependencies_for_word_for_module;
pub use crate::registry_invocation::original_procedure_call::original_procedure_parameters;
pub use crate::registry_invocation::original_procedure_call::original_procedure_scalar_bindings;
pub use crate::registry_invocation::original_procedure_call::original_source_procedure_calls_for_word_for_module;
pub use crate::registry_invocation::original_procedure_call::original_source_procedure_ids_for_word_for_module;
pub use crate::registry_invocation::original_word_data::OriginalSourceArgument;
pub use crate::registry_invocation::original_word_data::original_argument_command_effect;
pub use crate::registry_invocation::original_word_data::original_command_words_for_module;
pub use crate::registry_invocation::original_word_data::original_literal_argument_data;
pub use crate::registry_invocation::original_word_data::original_literal_argument_data_for_module;
pub use crate::registry_invocation::original_word_data::original_lowered_expression_syntax;
pub use crate::registry_invocation::original_word_data::original_source_argument_for_module;
pub use crate::registry_invocation::original_word_data::original_source_argument_for_script;
pub use crate::registry_invocation::source_model_operations::original_logical_operation_invocation_with_metadata_context;
pub use crate::registry_invocation::source_model_operations::original_source_model_operation_invocation_with_metadata_context;
pub use crate::registry_invocation::word_resolution::resolve_command_tokens_with_metadata_context;
pub use crate::word_subst::SingleCommandSourcePart;
pub use crate::word_subst::SingleCommandSourcePurpose;
pub use crate::word_subst::checked_inventory::checked_lifted_calls;
pub use crate::word_subst::single_command_source_parts;
