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

//! Work package P05 of item 264a: `tcl-compiler`'s registry-reading unit tests
//! from these `src` modules, moved here or rewritten against the public API
//! (`docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`).
//! One file per source module; shared builders are in `crate::unit_support`.
//!
//! - `command_binding/object_callbacks`
//! - `command_binding/object_instance`
//! - `command_binding/origin_inventory`
//! - `command_binding/original_alias_creation`
//! - `command_binding/original_body_namespace`
//! - `command_binding/original_callback_lookup`
//! - `command_binding/original_class_factory_transfer`
//! - `command_binding/original_command_mutation`
//! - `command_binding/original_command_table`
//! - `command_binding/original_compiled_list_owner_join_tests`
//! - `command_binding/original_compiler_effects`
//! - `command_binding/original_definition_body_purpose_tests`
//! - `command_binding/original_explicit_script_purpose_tests`
//! - `command_binding/original_literal_argv_rewrite`
//! - `command_binding/original_logical_source_layout_tests`
//! - `command_binding/original_math_function`
//! - `command_binding/original_missing_command`
//! - `command_binding/original_name_value`
//! - `command_binding/original_namespace_binding`
//! - `command_binding/original_namespace_body`
//! - `command_binding/original_namespace_deletion`
//! - `command_binding/original_namespace_ensure`
//! - `command_binding/original_namespace_path`
//! - `command_binding/original_restoration_obligation_tests`
//! - `command_binding/original_restored_nested_declaration_tests`
//! - `command_binding/original_script_parse_entry_tests`
//! - `command_binding/original_variable_compilation`
//! - `command_binding/original_variable_inventory`
//! - `command_binding/own_object_configuration`
//! - `command_binding/point_extents`
//! - `command_binding/pre_handler_failure`
//! - `command_binding/read_store_schedule`
//! - `command_binding/receiver_self`
//! - `command_binding/receiver_variable_inventory`
//! - `command_binding/registered_class_factory`
//! - `command_binding/retained_body_inventory`
//! - `command_binding/retained_source`
//! - `command_binding/retained_source_read_configuration_tests`
//! - `command_binding/root_layout_extents`
//! - `command_binding/rule_declaration`
//! - `command_binding/runtime_entry`
//! - `command_binding/scalar_body_alpha`
//! - `command_binding/selected_replay_formal_tests`
//! - `command_binding/semantic_equality`
//! - `command_binding/shared_noop_source_join_tests`
//! - `command_binding/source_alias_lookup_tests`
//! - `command_binding/source_analysis_cache`
//! - `command_binding/source_analysis_entry`
//! - `command_binding/source_argument_syntax`
//! - `command_binding/source_callable_static_tests`
//! - `command_binding/source_catalogue_advice`
//! - `command_binding/source_command_world`
//! - `command_binding/source_declared_command`
//! - `command_binding/source_declared_method_template`
//! - `command_binding/source_file`
//! - `command_binding/source_loop`
//! - `command_binding/source_name_lookup`
//! - `command_binding/source_point_entry`
//! - `command_binding/source_read_scope`
//! - `command_binding/source_representation`
//! - `command_binding/source_transition_advice`
//! - `command_binding/source_variable_access_tests`
//! - `command_binding/source_walk`
//! - `command_binding/standalone_document_layout_tests`
//! - `command_binding/substitution_template`
//! - `command_binding/tests`
//! - `command_binding/trace_registrations`
//! - `command_binding/trusted_package_transfer`
//! - `command_binding/unavailable_source_read_configuration_tests`
//! - `command_binding/variable_access_owners`
//! - `command_binding/variable_observers`
//! - `command_binding/variable_outputs`
//! - `command_binding/vendor_catalogue_advice`

mod command_binding_tests;
mod object_callbacks;
mod object_instance;
mod origin_inventory;
mod origin_inventory_original_math_body_purpose_tests;
mod original_alias_creation;
mod original_body_namespace;
mod original_callback_lookup;
mod original_class_factory_transfer;
mod original_command_mutation;
mod original_command_table;
mod original_command_table_conditional_catalogue_source_tests;
mod original_definition_body_purpose_tests;
mod original_literal_argv_rewrite;
mod original_logical_source_layout_tests;
mod original_math_function;
mod original_missing_command;
mod original_name_value_graph_tests;
mod original_namespace_binding;
mod original_namespace_body;
mod original_namespace_deletion;
mod original_namespace_ensure;
mod original_namespace_path;
mod original_restoration_obligation_tests;
mod original_script_parse_entry_tests;
mod original_variable_inventory;
mod own_object_configuration;
mod own_object_configuration_original_configuration_body_purpose_tests;
mod pre_handler_failure_entered_site_tests;
mod read_store_schedule;
mod receiver_self;
mod registered_class_factory;
mod retained_body_inventory;
mod retained_source;
mod rule_declaration;
mod runtime_entry;
mod scalar_body_alpha;
mod semantic_equality;
mod source_alias_lookup_tests;
mod source_analysis_entry_original_source_config_owner_tests;
mod source_analysis_entry_source_entry_tests;
mod source_callable_static_tests;
mod source_catalogue_advice;
mod source_command_world;
mod source_declared_command;
mod source_declared_method_template;
mod source_file;
mod source_loop;
mod source_name_lookup;
mod source_point_entry_unavailable_entry_reborrow_controls;
mod source_representation;
mod source_transition_advice;
mod source_transition_advice_body_effects_logical_body_inventory_tests;
mod source_transition_advice_body_effects_ordered_condition_uncertainty_tests;
mod source_transition_advice_body_effects_original_expression_catalogue_tests;
mod source_transition_advice_body_effects_original_source_expression_topology_tests;
mod source_transition_advice_body_effects_possible_occupant_lookup_tests;
mod source_transition_advice_logical_body;
mod source_transition_advice_logical_lambda_formatting;
mod source_transition_advice_logical_math;
mod source_transition_advice_logical_navigation;
mod source_transition_advice_logical_procedure_invocation;
mod source_transition_advice_logical_word_geometry;
mod source_transition_advice_native_autoload_source;
mod source_transition_advice_native_baseline;
mod source_transition_advice_produced_prefix;
mod source_transition_advice_registered_instance;
mod source_transition_advice_registered_instance_inherited_registered_provider_tests;
mod source_transition_advice_source_callback;
mod source_transition_advice_source_class;
mod source_transition_advice_source_class_publications;
mod source_transition_advice_source_class_reference;
mod source_transition_advice_source_configured_class;
mod source_transition_advice_source_instance;
mod source_transition_advice_source_point_nested_source_point_controls;
mod source_transition_advice_source_point_quiet_variable_normal_graph_controls;
mod source_transition_advice_source_procedure;
mod source_transition_advice_source_procedure_original_captured_call_controls;
mod source_transition_advice_source_procedure_publications;
mod source_transition_advice_source_publication_proposal;
mod source_transition_advice_source_relation_provider_logical_relation_candidate_currency_tests;
mod source_variable_access_tests;
mod source_walk_native_definition_absent_namespace_tests;
mod substitution_template;
mod trace_registrations;
mod trusted_package_transfer;
mod variable_observers;
mod variable_outputs;
mod vendor_catalogue_advice;
