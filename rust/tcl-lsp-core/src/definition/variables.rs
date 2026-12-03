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

//! Variable declaration and cross-document coordinate adapters.

pub(crate) use tcl_ide_names::variable_queries::{
    ParamListPosition, SourceScopeBodySpans, global_vars_needing_qualification,
    lookup_var_in_scope_chain, lookup_var_read_at, offset_is_in_parameter_list,
    parameter_list_position_at, scope_body_spans_at, source_frame_extent,
    substituting_var_at_position, var_def_at_declaration_offset, visible_variable_names,
};
pub use tcl_ide_names::variable_queries::{
    original_variable_cursor_retained, original_variable_occurrence_at,
};

pub use tcl_ide_names::variable_symbol::qualified_variable_cell_at;
