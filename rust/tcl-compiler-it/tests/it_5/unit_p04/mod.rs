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

//! Work package P04 of item 264a: `tcl-compiler`'s registry-reading unit tests
//! from these `src` modules, moved here or rewritten against the public API
//! (`docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`).
//! One file per source module; shared builders are in `crate::unit_support`.
//!
//! - `analyser/authenticated_report`
//! - `analyser/bounds_checks`
//! - `analyser/class_hierarchy`
//! - `analyser/class_lattice`
//! - `analyser/commands`
//! - `analyser/diagnostic_subject`
//! - `analyser/dispatch`
//! - `analyser/indirection`
//! - `analyser/input`
//! - `analyser/interp_visibility`
//! - `analyser/irules_event_checks`
//! - `analyser/item_tree`
//! - `analyser/logical_variable_alpha`
//! - `analyser/name_producer_tests`
//! - `analyser/original_definer`
//! - `analyser/original_members`
//! - `analyser/per_item`
//! - `analyser/provider_definition`
//! - `analyser/recovery`
//! - `analyser/scope`
//! - `analyser/snapshot`
//! - `analyser/source_integrity`
//! - `analyser/syntax_checks`
//! - `analyser/tk_checks`
//! - `analyser/types`
//! - `analyser/utils`
//! - `analyser/variable_alias_templates`
//! - `analyser/variable_source_declarations`

mod authenticated_report;
mod authenticated_report_body_correspondence;
mod bounds_checks_original_body_parser_purpose_tests;
mod bounds_checks_original_list_descent_purpose_tests;
mod bounds_checks_source_index;
mod bounds_checks_tests;
mod class_hierarchy_original_metadata;
mod class_hierarchy_original_metadata_source_method_reference;
mod class_hierarchy_source_class_object_member_kind_controls;
mod class_hierarchy_source_class_object_unicode_body_controls;
mod class_hierarchy_source_member_kind_controls;
mod class_hierarchy_source_native_counted_member_name_controls;
mod class_hierarchy_tests;
mod class_lattice;
mod commands_original_command_variable_geometry_tests;
mod commands_original_conditional_variable_read_tests;
mod commands_original_lexical_source_inventory_tests;
mod commands_original_nested_source_tests;
mod commands_original_script_body_inventory_tests;
mod commands_tests;
mod diagnostic_subject;
mod diagnostic_subject_callback;
mod dispatch;
mod indirection;
mod input;
mod input_entry_frame_tests;
mod interp_visibility_tests;
mod irules_event_checks_tests;
mod item_tree;
mod logical_variable_alpha;
mod name_producer_tests;
mod original_definer;
mod original_members_tests;
mod per_item_original_configured_entry_tests;
mod per_item_original_parent_purpose_tests;
mod per_item_tests;
mod provider_definition;
mod recovery;
mod scope_constant_values;
mod scope_logical_alias_occurrence_tests;
mod scope_logical_array_indices;
mod scope_original_interpreter_scope_relation_controls;
mod scope_original_parent_purpose_tests;
mod scope_original_positioned_reference_tests;
mod scope_original_reference_form_scope_tests;
mod scope_tests;
mod snapshot;
mod source_integrity;
mod syntax_checks;
mod tk_checks;
mod types_lexical_source_advice_domain_tests;
mod types_logical_members;
mod types_logical_object_members;
mod types_logical_procedures;
mod types_original_body_syntax_request_tests;
mod types_original_completed_world_transport_tests;
mod types_original_constructor_call;
mod types_original_declaration_inventory_tests;
mod types_original_definition_metadata_tests;
mod types_original_definition_suffix_purpose_tests;
mod types_original_linked_member;
mod types_original_member_context;
mod types_original_members;
mod types_original_namespace_export_inventory_tests;
mod types_original_namespace_operand_tests;
mod types_original_namespace_pattern_tests;
mod types_original_namespace_unknown_tests;
mod types_original_properties;
mod types_original_receiver_body;
mod types_original_source_context_tests;
mod types_source_alias_coverage_tests;
mod types_variable_renames;
mod utils_original_configured_recovery_tests;
mod utils_tests;
mod variable_alias_templates;
mod variable_source_declarations;
