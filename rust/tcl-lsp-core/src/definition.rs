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

//! Compatibility entry points for definition and original lookup.

pub use tcl_ide_model::positions::{LspRange, span_to_range};
pub(crate) use tcl_ide_model::positions::{byte_offset_at, utf16_col_to_char_col, utf16_len};

mod command_heads;
#[cfg(test)]
mod method_receivers;
mod variables;

pub use command_heads::{OriginalAutoloadRequest, original_autoload_request_at};
#[cfg(test)]
pub(crate) use method_receivers::instance_method_at_cursor;
pub use tcl_ide_names::call_resolution::{
    CallResolution, ProgramExports, command_head_and_namespace_at, forced_import_shadows_call,
    indirection_pending_at, program_forced_import_abstains,
};
pub(crate) use tcl_ide_names::call_resolution::{
    command_indirection, ensemble_called_procedure, ensemble_subcommand_target,
    forced_import_shadows, import_chain_target, innermost_namespace_at, invocation_head_at,
    namespace_context_at, offset_is_command_head, proc_declaration_at, resolve_called_proc,
    resolve_class_target_at, resolve_proc_target_at, resolved_indirect_head_proc,
};
pub(crate) use tcl_ide_names::command_invocation::invocation_reference_at;
pub(crate) use tcl_ide_names::itcl_class_procs::itcl_class_proc_target;
pub use tcl_ide_names::itcl_class_procs::itcl_class_proc_target_at;
pub(crate) use tcl_ide_names::method_receivers::{
    MethodBucket, canonicalise_class, enclosing_class_at, lattice_singleton_class,
    logical_receiver_candidate_at, original_instance_method_at_cursor,
};
use tcl_ide_names::object_dispatch::lookup_class_member;
pub use tcl_ide_names::object_dispatch::{ExternalObjectDispatchMask, object_dispatch_mask};
pub(crate) use tcl_ide_names::object_dispatch::{
    declared_class_at, declared_self_dispatch_at, object_member_state_at,
};
pub(crate) use tcl_ide_names::workspace_classes::class_definition_grammar;
pub use tcl_ide_nav::definition::{definition, definition_with};
pub(crate) use variables::{
    ParamListPosition, SourceScopeBodySpans, global_vars_needing_qualification,
    lookup_var_in_scope_chain, lookup_var_read_at, offset_is_in_parameter_list,
    parameter_list_position_at, scope_body_spans_at, source_frame_extent,
    substituting_var_at_position, var_def_at_declaration_offset, visible_variable_names,
};
pub use variables::{
    original_variable_cursor_retained, original_variable_occurrence_at, qualified_variable_cell_at,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod configured_receiver_head_tests;
