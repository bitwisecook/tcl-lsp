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

//! Source name and declaration services for Tcl IDE features.

// Naming a retained realm walks the compiler's nested shared binding proofs.
#![recursion_limit = "256"]

pub mod call_resolution;
pub mod called_constructor;
pub mod caller_frame;
pub mod command_invocation;
pub mod declaration_outline;
pub mod declarations;
pub mod instance_variables;
pub mod itcl_class_procs;
pub mod logical_call_target;
pub mod math_function_symbol;
pub mod member_census;
pub mod member_selection;
pub mod method_receivers;
pub mod method_symbol;
pub mod named_variables;
pub mod namespace_import;
pub mod namespace_symbol;
pub mod next_dispatch;
pub mod object_dispatch;
pub mod oo_dispatch;
pub mod original_indexed_location;
pub mod original_name_edit;
pub mod original_oo;
pub mod original_source_views;
pub mod package_advice;
pub mod procedure_symbol;
pub mod receiver_identity;
pub mod refactor_edit;
pub mod registered_instance;
pub mod source_documentation;
pub mod source_graph;
pub mod variable_queries;
pub mod variable_symbol;
pub mod variable_symbols;
pub mod vendor_declaration;
pub mod workspace_classes;
pub mod workspace_invocations;
pub mod workspace_records;
pub mod written_call;
pub mod written_member;
