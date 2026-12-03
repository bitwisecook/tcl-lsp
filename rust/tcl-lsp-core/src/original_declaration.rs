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

//! Current readonly declaration identities and bounded editor wire locators.
//!
//! A wire locator reselects a retained identity; it cannot manufacture an
//! original operand, command installation, dispatch entry or edit capability.

#[cfg(test)]
use tcl_ide_model::wire_session::EditorWireSession;

pub use tcl_ide_model::source_declaration::{OriginalDeclarationIdentity, OriginalDeclarationRole};
pub use tcl_ide_names::declarations::{
    OriginalClassInventory, OriginalDeclarationDocument, invocation_targets_declaration,
    invocation_targets_declaration_in, literal_name_matches_publication, literal_name_matches_slot,
    math_function_targets_declaration_in, member_candidate_identity,
    original_declarations as declarations, select, select_at_offset,
};

mod readonly_references;
pub(crate) use tcl_compiler::source_graph::reference_matches_declaration;
mod registry;

pub use readonly_references::{
    ReadonlyReferenceCoverage, ReadonlyReferenceReport, readonly_reference_report, reference_spans,
};
pub use registry::{
    LogicalCallHostPublication, OriginalDeclarationHandle, OriginalDeclarationRegistry,
    OriginalSourceViewPublication,
};
pub(crate) use tcl_ide_names::member_census::{
    CommandRenameMember, class_relation_member, class_visibility_member, command_rename_member,
    complete_member_name_census, word_member_mentions,
};

#[cfg(test)]
mod logical_session_tests;

#[cfg(test)]
mod source_view_publication_tests;
