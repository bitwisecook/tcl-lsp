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
