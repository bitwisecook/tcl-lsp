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

//! Source documentation over an independently selected current interpretation.

use tcl_ide_model::publication::OriginalSourceViewPublication;
use tcl_ide_names::original_source_views::{
    OriginalSourceViewDeclaration, OriginalSourceViewDocument, procedure_document,
    projected_publications, region_owns_cursor, selected_view,
};

use crate::hover::Hover;

/// Exact schema operand ownership can select an interpreted documentation view.
/// This grants no variable value, invocation target or execution authority.
#[must_use]
pub fn hover_publications(
    uri: &str,
    offset: u32,
    documents: &[OriginalSourceViewDocument<'_>],
) -> Option<Vec<OriginalSourceViewPublication>> {
    projected_publications(uri, offset, documents, |owner, offset| {
        if region_owns_cursor(owner, offset)? {
            return Some(true);
        }
        crate::hover::source_documentation_region_owns_cursor(
            owner.document.source,
            owner.document.analysis,
            offset,
            owner.region?,
        )
    })
}

/// Documentation from this exact selected interpretation and declaration.
/// The host must retain and recheck the physical publication ancestry.
#[must_use]
pub fn procedure_hover(
    selected: &OriginalSourceViewDeclaration,
    documents: &[OriginalSourceViewDocument<'_>],
) -> Option<Hover> {
    let owner = procedure_document(selected, documents)?;
    crate::hover::original_source_procedure_hover(owner.source, owner.analysis, &selected.identity)
}

/// Source-only schema or root-special-variable documentation from one exact
/// current interpretation. The host independently leases its ancestry.
#[must_use]
pub fn documentation_hover(
    publication: &OriginalSourceViewPublication,
    offset: u32,
    documents: &[OriginalSourceViewDocument<'_>],
) -> Option<Hover> {
    let owner = selected_view(publication, documents)?;
    if let Some(region) = owner.region {
        crate::hover::source_documentation_region_owns_cursor(
            owner.document.source,
            owner.document.analysis,
            offset,
            region,
        )?
        .then_some(())?;
    }
    let position = tcl_lexer::LineIndex::new_lsp(owner.document.source)
        .position_at_utf16(offset, owner.document.source);
    crate::hover::source_documentation_hover(
        owner.document.source,
        position.line,
        position.character.get(),
        owner.document.analysis,
    )
}
