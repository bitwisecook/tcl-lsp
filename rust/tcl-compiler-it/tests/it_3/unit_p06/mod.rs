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

//! Work package P06 of item 264a: `tcl-compiler`'s registry-reading unit tests
//! from these `src` modules, moved here or rewritten against the public API
//! (`docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`).
//! One file per source module; shared builders are in `crate::unit_support`.
//!
//! - `command_binding/argument_reads`
//! - `command_binding/array_destruction`
//! - `command_binding/array_iteration`
//! - `command_binding/binding_value_fixpoint_probe`
//! - `command_binding/body_template`
//! - `command_binding/cfg_lookup_context`
//! - `command_binding/command_mutations`
//! - `command_binding/command_observers`
//! - `command_binding/command_presence`
//! - `command_binding/command_publication`
//! - `command_binding/command_reference`
//! - `command_binding/compiled_invocation`
//! - `command_binding/compiled_preflight`
//! - `command_binding/compiler_inventory`
//! - `command_binding/conditional_body`
//! - `command_binding/conditional_expression_tests`
//! - `command_binding/conditional_source`
//! - `command_binding/constructor_execution`
//! - `command_binding/declaration_body_ownership`
//! - `command_binding/declaration_flow`
//! - `command_binding/declaration_layout`
//! - `command_binding/declaration_lookup`
//! - `command_binding/declaration_preview`
//! - `command_binding/default_manufacture_advice`
//! - `command_binding/deferred_body_index`
//! - `command_binding/deferred_forward`
//! - `command_binding/deferred_method`
//! - `command_binding/deferred_namespace_index`
//! - `command_binding/definition_reference_inventory`
//! - `command_binding/dictionary_scope`
//! - `command_binding/ensemble_compilation`
//! - `command_binding/evaluated_word`
//! - `command_binding/executed_script_source`
//! - `command_binding/expression_operand_advice`
//! - `command_binding/expression_preparation`
//! - `command_binding/formal_call_advice`
//! - `command_binding/formal_topology`
//! - `command_binding/formal_value`
//! - `command_binding/frozen_arguments`
//! - `command_binding/future_bodies`
//! - `command_binding/generated_procedures`
//! - `command_binding/hosted_procedure_body`
//! - `command_binding/hosted_storage_entry_tests`
//! - `command_binding/incomplete_body_metadata`
//! - `command_binding/insertion_template`
//! - `command_binding/interpreter_manufacture`
//! - `command_binding/invocation_reads`
//! - `command_binding/keyed_update_store`
//! - `command_binding/layout_projection_memo`
//! - `command_binding/lifecycle_advice`
//! - `command_binding/linked_definition`
//! - `command_binding/literal_object_pool`
//! - `command_binding/logical_definition`
//! - `command_binding/logical_dispatch_purpose_tests`
//! - `command_binding/logical_operation`
//! - `command_binding/logical_source_advice_join_tests`
//! - `command_binding/logical_word_values`
//! - `command_binding/materialized_footprint`
//! - `command_binding/math_occurrence`
//! - `command_binding/method_prefix`
//! - `command_binding/named_arguments`
//! - `command_binding/named_invocation`
//! - `command_binding/named_manufacture`
//! - `command_binding/namespace_context`
//! - `command_binding/namespace_slots`
//! - `command_binding/native_class_factory_roles`
//! - `command_binding/native_list_assignment`
//! - `command_binding/native_result`
//! - `command_binding/native_string_access`
//! - `command_binding/native_variable_tables`
//! - `command_binding/normal_result`
//! - `command_binding/normal_variable_continuation`
//! - `command_binding/numeric_operand_cache`

mod argument_reads;
mod array_iteration;
mod cfg_lookup_context;
mod command_mutations;
mod command_observers;
mod command_presence;
mod command_reference;
mod compiled_invocation;
mod compiled_invocation_original_logical_compiler_purpose_tests;
mod compiled_preflight;
mod compiled_preflight_ordered_locals;
mod compiler_inventory;
mod compiler_inventory_policy_tests;
mod conditional_body_native_context_tests;
mod conditional_body_original_body_frame_tests;
mod conditional_expression_tests;
mod conditional_source_continuation_controls;
mod conditional_source_finite_cut_controls;
mod conditional_source_region_closed_publication;
mod conditional_source_region_controls;
mod conditional_source_region_declaration_dependency_controls;
mod conditional_source_region_foreign_completed_region_controls;
mod conditional_source_region_sequential_controls;
mod constructor_execution;
mod declaration_flow;
mod declaration_flow_evaluation;
mod declaration_layout;
mod declaration_layout_logical_purpose_tests;
mod declaration_layout_original_logical_declaration_receipt_tests;
mod declaration_preview;
mod deferred_forward;
mod deferred_method;
mod definition_reference_inventory;
mod dictionary_scope;
mod ensemble_compilation_native_mapping_tests;
mod evaluated_word;
mod executed_script_source;
mod expression_preparation;
mod frozen_arguments;
mod future_bodies;
mod generated_procedures_implementation_tests;
mod generated_procedures_original_native_body_tests;
mod hosted_procedure_body;
mod hosted_storage_entry_tests;
mod incomplete_body_metadata;
mod interpreter_manufacture;
mod invocation_reads;
mod keyed_update_store;
mod lifecycle_advice;
mod linked_definition;
mod literal_object_pool;
mod logical_definition;
mod logical_dispatch_purpose_tests;
mod logical_operation;
mod materialized_footprint;
mod math_occurrence;
mod method_prefix;
mod named_arguments;
mod named_invocation;
mod named_manufacture;
mod namespace_context_native_root_tests;
mod native_list_assignment;
mod native_result;
mod native_string_access;
mod normal_result;
mod normal_variable_continuation;
mod numeric_operand_cache;
