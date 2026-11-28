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

//! Work package P03 of item 264a: `tcl-compiler`'s registry-reading unit tests
//! from these `src` modules, moved here or rewritten against the public API
//! (`docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`).
//! One file per source module; shared builders are in `crate::unit_support`.
//!
//! - `analyser/handlers`
//! - `analyser/oo`
//! - `analyser/param_traits`
//! - `analyser/state`

mod handlers_classes_class_definitions;
mod handlers_classes_class_factories;
mod handlers_classes_static_provenance;
mod handlers_code_loading;
mod handlers_command_aliases;
mod handlers_control_flow;
mod handlers_definition_warnings;
mod handlers_direct_original_class_body_tests;
mod handlers_ensembles;
mod handlers_interpreters;
mod handlers_name_resolution;
mod handlers_namespaces;
mod handlers_original_native_namespace_path_tests;
mod handlers_original_optlist_declaration_tests;
mod handlers_original_parent_purpose_tests;
mod handlers_original_registry_symbol_tests;
mod handlers_original_static_declaration_tests;
mod handlers_procedures;
mod handlers_retained_static_context_tests;
mod handlers_safe_interpreters;
mod handlers_scope_aliases;
mod handlers_script_parameters;
mod handlers_value_provenance;
mod handlers_written_variables;
mod oo_definition_aborts;
mod oo_lifecycle_formal_tests;
mod oo_member_effects;
mod oo_member_references;
mod oo_member_visibility;
mod oo_method_bodies;
mod oo_retained_member_source;
mod oo_snit_and_itcl;
mod oo_unknown_proc;
mod oo_wrapper_blocks;
mod param_traits_body_scan;
mod param_traits_caller_frame;
mod param_traits_command_traits;
mod param_traits_original_name_data_tests;
mod param_traits_original_parameter_roles;
mod param_traits_resolved_heads;
mod param_traits_script_parameters;
mod state_analysis_entries;
mod state_definitions_and_instances;
mod state_flow_diagnostics;
mod state_ignored_catch_results;
mod state_injection_warnings;
mod state_malformed_if;
mod state_nested_invocations;
mod state_recorded_aliases_and_patterns;
mod state_retained_configuration_consumer_tests;
mod state_syntax_recovery;
mod state_unknown_subcommands;
mod state_usage_lints;
