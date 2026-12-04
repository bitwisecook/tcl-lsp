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

//! LSP projection of retained logical call hierarchy advice.

use ls_types::{CallHierarchyItem, Range, SymbolKind};
use tcl_ide_model::publication::LogicalCallHostPublication;
use tcl_ide_names::declarations::OriginalDeclarationDocument;
use tcl_ide_nav::call_hierarchy::{LogicalCallAdvice, LogicalCallHierarchyItem};
use tcl_ide_nav::declaration_registry::OriginalDeclarationRegistry;
use tcl_lsp_session::positions::lift_lsp_range;

/// Possible positive LSP items and edges from one current logical call advice.
pub struct LogicalCallProjection {
    /// The items returned by prepare, in advice order.
    pub items: Vec<CallHierarchyItem>,
    /// The endpoints and source ranges returned by incoming or outgoing walks.
    pub edges: Vec<(CallHierarchyItem, Vec<Range>)>,
}

/// Validate the typed advice and project it under the host's source and index lease.
///
/// The caller supplies the retained document inventory and the publication minted
/// under that lease. The response carries possible positives only. An unavailable
/// item or edge withholds the entire response.
#[must_use]
pub fn project_logical_call_advice(
    advice: &LogicalCallAdvice,
    documents: &[OriginalDeclarationDocument<'_>],
    registry: &mut OriginalDeclarationRegistry,
    publication: &LogicalCallHostPublication,
) -> Option<LogicalCallProjection> {
    if !advice.is_current(documents) {
        return None;
    }
    let items = advice
        .possible_source_items()
        .iter()
        .map(|item| lift_logical_call_item(item, registry, publication))
        .collect::<Option<Vec<_>>>()?;
    let edges = advice
        .possible_source_edges()
        .iter()
        .map(|edge| {
            Some((
                lift_logical_call_item(edge.item(), registry, publication)?,
                edge.possible_source_ranges()
                    .iter()
                    .copied()
                    .map(lift_lsp_range)
                    .collect(),
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(LogicalCallProjection { items, edges })
}

fn lift_logical_call_item(
    selected: &LogicalCallHierarchyItem,
    registry: &mut OriginalDeclarationRegistry,
    publication: &LogicalCallHostPublication,
) -> Option<CallHierarchyItem> {
    let identity = selected.identity();
    let handle = OriginalDeclarationRegistry::issue_logical_call(
        registry,
        identity.clone(),
        publication.clone(),
    )?;
    let item = selected.presentation();
    Some(CallHierarchyItem {
        name: item.name.clone(),
        kind: SymbolKind::FUNCTION,
        tags: None,
        detail: item.detail.clone(),
        uri: identity.uri().parse().ok()?,
        range: lift_lsp_range(item.range),
        selection_range: lift_lsp_range(item.selection_range),
        data: Some(serde_json::json!({ "logicalCallHierarchy": handle })),
    })
}
