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

//! Core workspace and readonly reference adapters for original method symbols.

use std::ops::ControlFlow;
use tcl_compiler::analyser::{AnalysisResult, ClassDef};
use tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
use tcl_ide_names::method_symbol;
use tcl_model::class_members::MemberSide;

use crate::original_member_rename::original_member_occurrence_census;
use crate::workspace_index::WorkspaceIndex;

pub(crate) use tcl_ide_names::method_symbol::candidate_for_analysis;
pub use tcl_ide_names::method_symbol::{
    OriginalMethodCandidate, OriginalMethodQuery, local_candidate, select, source_queries,
};
pub use tcl_ide_nav::references::local_reference_spans;

/// Readonly navigation purpose, independent of lookup or edit authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalMethodNavigation {
    /// The independently owned canonical declaration.
    Declaration,
    /// Authentic selector occurrences, with an explicit declaration policy.
    References {
        /// Include the canonical declaring operand among the source occurrences.
        include_declaration: bool,
    },
}

/// Select a document-owned method through the workspace's original command
/// publications and declaration inventories.
pub fn candidate(
    index: &WorkspaceIndex,
    caller_uri: &str,
    query: &OriginalMethodQuery,
) -> ControlFlow<Option<OriginalMethodCandidate>> {
    method_symbol::candidate(index, caller_uri, query)
}

/// Readonly member advice for an independently owned class and member side.
#[must_use]
pub fn member_metadata_candidate(
    index: &WorkspaceIndex,
    owner_uri: &str,
    class: &SourceDeclarationMetadata<ClassDef>,
    selector: &SignatureSourceNameInput,
    side: MemberSide,
) -> Option<OriginalMethodCandidate> {
    method_symbol::member_metadata_candidate(index, owner_uri, class, selector, side)
}

/// Reporting-only source occurrences under an exact canonical member identity.
#[must_use]
pub fn readonly_local_reference_report(
    source: &str,
    analysis: &AnalysisResult,
    target: &OriginalMethodCandidate,
    include_declaration: bool,
) -> Option<crate::original_declaration::ReadonlyReferenceReport> {
    tcl_ide_nav::references::readonly_local_reference_report(
        source,
        analysis,
        target,
        include_declaration,
        Some(original_member_occurrence_census),
    )
}
