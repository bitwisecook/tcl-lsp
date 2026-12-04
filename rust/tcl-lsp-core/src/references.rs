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

//! Reference and highlight entry points for core callers.

pub(crate) use tcl_ide_model::dispatch_regions::DispatchRegionCensus;
pub(crate) use tcl_ide_names::member_selection::{MemberSel, resolve_member_span};
pub use tcl_ide_nav::references::{
    HighlightKind, InheritedReceiverFacts, callback_prefix_method_receiver_at_cursor,
    document_highlights, document_highlights_in_program, method_next_dispatch_spans,
    method_reference_spans_in_document, obj_method_call_sites, references, references_in_program,
};
pub(crate) use tcl_ide_nav::references::{
    collect_member_bodies, collect_member_bodies_scoped, inherited_method_call_sites,
    invocation_calls_named, invocation_calls_proc, invocation_references_class,
    invocation_references_proc, list_built_self_method_target_at_cursor,
    logical_class_command_method_sites, member_reference_inventory, member_reference_spans,
    method_references_for_class, proc_reference_spans, scan_method_sites, scan_my_method_sites,
    strip_var_decoration, unproved_callback_method_selector,
};
