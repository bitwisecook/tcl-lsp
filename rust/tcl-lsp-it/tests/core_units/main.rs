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

#![recursion_limit = "256"]

#[path = "../common/registry.rs"]
mod common;
#[path = "../common/edit_host.rs"]
mod edit_host;
#[path = "../common/rename_host.rs"]
mod rename_host;
#[path = "../common/token_host.rs"]
mod token_host;

pub(crate) fn install_surfaces() {
    common::install_surfaces();
}

mod bigip;
mod call_hierarchy;
mod caller_frame;
mod code_actions;
mod code_lens;
mod completion;
mod completion_provider;
mod conditional_user_signature_transport_controls;
mod declaration;
mod declaration_outline;
mod declaration_wire;
mod definition;
mod definition_receiver_contracts;
mod diagnostic_policy;
mod diagnostic_report;
mod diagnostic_subject;
mod document_floor;
mod document_links;
mod document_symbols;
mod executable_regions;
mod expr_context;
mod file_ops;
mod folding;
mod formatting;
mod graphs;
mod hover;
mod ilx_navigation;
mod implementation;
mod inlay_hints;
mod irule_targets;
mod irules_context;
mod irules_object_refs;
mod linked_editing_range;
mod math_function_symbol;
mod method_symbol;
mod method_symbol_own;
mod oo_body;
mod original_call_hierarchy;
mod original_declaration;
mod original_indexed_location;
mod original_invocation;
mod original_member_rename;
mod original_name_edit;
mod original_oo;
mod original_source_views;
mod package_resolver;
mod package_resolver_host;
mod private_tcl_source_policy_wire_controls;
mod procedure_symbol;
mod receiver_identity;
mod refactor;
mod references;
mod rename;
mod semantic_tokens;
mod source_graph;
mod source_structure;
mod tk_preview;
mod type_hierarchy;
mod variable_symbol;
mod vendor_declaration;
mod workspace_index;
mod workspace_symbols;

mod dialect_ingress_tests;
mod minify;
mod named_variables;
mod namespace_import;
mod namespace_rename;
mod namespace_symbol;
mod original_command_rename;
mod original_context;
mod rename_safety;
mod selection_range;
mod signature_help;
mod source_style;
mod sslictcl_diagnostics;
mod type_definition;
