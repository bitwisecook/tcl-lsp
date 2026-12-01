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

mod authored_math;
mod authored_package;
mod authored_rule_callables;
mod authored_tmm_static;
mod byte_array_result_tests_unit;
mod command_cleanup;
mod commands;
mod definition_compiler_registration_tests;
mod execution_name_policy;
mod family_b_tests;
mod jim_local;
mod jim_table_key_tests;
mod logical_eval_source;
mod logical_uplevel_source;
mod native_alias_registration_tests;
mod native_cache_tests;
mod native_cache_tests_unit;
mod native_catch_info_exists_slot_tests;
mod native_child_alias_publication_tests;
mod native_child_constructor_tests;
mod native_child_constructor_tests_unit;
mod native_command_holder_tests;
mod native_command_names;
mod native_command_start_layout_tests;
mod native_compiled_append;
mod native_compiled_locals;
mod native_control_expression_tests;
mod native_definition_registration_tests;
mod native_dictionary;
mod native_dying_descendant_tests;
mod native_ensemble_rewrite_tests;
mod native_error_log_tests;
mod native_error_variables;
mod native_execution_constants;
mod native_expression_bool_tests;
mod native_expression_bool_tests_unit;
mod native_foreach_range_tests;
mod native_hidden_namespace_context_tests;
mod native_index_lookup;
mod native_interpreter_paths;
mod native_introspection;
mod native_jim_import;
mod native_jim_increment;
mod native_jim_links;
mod native_jim_lookup;
mod native_name_consumers;
mod native_name_operands;
mod native_name_queries;
mod native_namespace_address_tests;
mod native_namespace_command_query_tests;
mod native_namespace_names;
mod native_namespace_origin_tests;
mod native_numeric_ops;
mod native_oo_bootstrap_inventory_tests;
mod native_operand_width_tests;
mod native_original_lookup;
mod native_precision_tests;
mod native_rename;
mod native_result_tests_unit;
mod native_scalar_ingress;
mod native_source_manifest_tests;
mod native_source_manifest_tests_unit;
mod native_substitution_entry_tests;
mod native_try_dispatch_tests;
mod native_upvar_info_exists_tests;
mod native_variable_inventory_policy_tests;
mod native_variable_names;
mod native_variable_query_tests;
mod object_materialization;
mod original_name_residual_tests_unit;
mod variable_trace_outcomes_tests;
