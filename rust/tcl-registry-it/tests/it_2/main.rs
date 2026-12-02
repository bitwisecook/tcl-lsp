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

//! `tcl-registry` integration tests assigned to CI shard 2, one module per
//! former test binary, linked once instead of 4 times
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

mod argparse_surface;
mod bpf_surface;
mod expect_surface;
mod f5_surface;
mod http_surface;
mod iapp_metadata;
mod irules_corpus;
mod irules_event_facts;
mod irules_events;
mod irules_evidence;
mod irules_policy;
mod irules_profiles;
mod irules_registry;
mod irules_taint;
mod itcl_surface;
mod name_lookup_issue_witnesses;
mod provider_relation;
mod snapshot;
mod spectcl_surface;
mod stdlib_moved;
mod tabulation_plan;
mod tcl_argument_roles;
mod tcl_body_roles;
mod tcl_command_prefixes;
mod tcl_control_arms;
mod tcl_effective_semantics;
mod tcl_format_pattern;
mod tcl_invocation_completion;
mod tcl_invocation_resolution;
mod tcl_native_registration;
mod tcl_registry_construction;
mod tcl_registry_lookup;
mod tcl_script_timing;
mod tcl_trait_queries;
mod tcl_variable_projection;
mod tcllib_surface;
mod tcltest_lifecycle;
mod thread_surface;
mod ticklecharts_surface;
mod tk_instance_descriptor;
mod tk_surface;
mod tmsh_syntax;

/// Install the shipped surfaces before a test's first registry read.
fn install_surfaces() {
    tcl_catalogue::install().expect("the shipped surface set installs");
}

mod tk_text;

mod tk_ttk_notebook;

mod tk_tk_cmd;

mod tk_winfo;

mod definition_grammar;
mod tcl_namespaces;
mod tk_script_timing;
mod tk_ttk_treeview;
mod tk_variable_projection;

mod authored_math_functions;
mod tcl_math_metadata;
mod tcl_native_compilation;
mod tcl_resolved_invocation;

mod tcl_jim_descriptors;
mod tcl_value_completion;
mod tcl_value_conditional_list_append;
mod tcl_value_conditional_list_index;
mod tcl_value_reference_body;

mod tcl_clause_grammar;
mod tcl_completion_route;
mod tcl_evaluation_context;

mod tcl_case_bodies;
mod tcl_iteration_entry;
mod tcl_model_context;
mod tcl_option_effect;
mod tcl_return_type;
mod tcl_selected_script_timing;

mod tcl_byte_array_effect;
mod tcl_codegen_stamp;
mod tcl_list_object_methods;
mod tcl_native_handler_path;
mod tcl_normal_source_case;

mod tcl_native_list_index_compilation;
mod tcl_native_namespace_string_compilation;
mod tcl_native_scalar_compilation;
mod tcl_native_string_compilation;
mod tcl_native_string_is_compilation;

mod tcl_native_argument_role_hook;
mod tcl_native_lowering;
mod tcl_native_selected_worker;
mod tcl_native_string_trim_compilation;
mod tcl_native_try;
mod tcl_native_vwait;
mod tcl_source_contracts;
mod tcl_taint;

mod tcl_channel_configuration;
mod tcl_intrinsic;
mod tcl_patterns;
mod tcl_representation;
mod tcl_traits;
mod tcl_variable_output;

mod tcl_declaration_keys;
mod tcl_regex_hazards;
mod tcl_role_consensus;
mod tcl_selected_try_lists;
mod tcl_source_empty_writes;

mod tcl_descriptor_contracts;
mod tcl_factory_profile;
mod tcl_role_capabilities;

mod tcl_native_dictionary_registry;
mod tcl_native_format_registry;
mod tcl_native_info_exists_registry;
mod tcl_native_mathop_registry;
mod tcl_native_named_worker_registry;
mod tcl_native_numeric_registry;
mod tcl_native_registered_worker_registry;
mod tcl_native_rmw_registry;
mod tcl_native_stock_list_registry;
mod tcl_native_tcloo_registry;
mod tcl_native_upvar_registry;

mod tcl_fallback_projection_compiler;

mod tcl_expr_surface;
mod tcl_expression_contracts;

mod tcl_p13_model;
