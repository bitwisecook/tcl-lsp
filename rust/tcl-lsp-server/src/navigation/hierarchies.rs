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

//! Type-hierarchy walks and cross-document call hierarchy.

use tcl_ide_nav::type_hierarchy as core_type_hierarchy;
use tower_lsp_server::jsonrpc;
use tower_lsp_server::ls_types::{SymbolKind, TypeHierarchyItem, Uri};

use crate::documents::DocumentSourceResult;
use tcl_lsp_session::positions::lift_lsp_range;

use crate::Backend;

impl Backend {
    /// Cross-file super/subtype targets for the type-hierarchy walk, resolved
    /// against the workspace class index.  Each entry is
    /// `(document-uri, qualified-name, name-span)` for a class defined in some
    /// (possibly other) document.
    ///
    /// For **subtypes**, the index resolves every class declaring `class_name`
    /// as a direct owner-aware superclass/mixin.  For **supertypes**, the
    /// written super/mixin names are read from the definition matching
    /// `selected_uri` (the class under the cursor), so a homonymous `::C` in
    /// an unrelated file can't contribute its own parents and the result is
    /// deterministic; the union over every homonym is used only as a fallback
    /// when the selected document isn't indexed.
    /// Shared supertype (`subtypes = false`) / subtype (`subtypes = true`)
    /// walk for one type-hierarchy item, resolving against the item's
    /// document.  Returns an empty list (not an error) when the document or
    /// class cannot be resolved, so the editor's hierarchy view degrades
    /// cleanly.
    pub(in super::super) async fn type_hierarchy_walk(
        &self,
        item: TypeHierarchyItem,
        subtypes: bool,
    ) -> jsonrpc::Result<Option<Vec<TypeHierarchyItem>>> {
        let uri = item.uri.clone();
        let Some(doc) = self.read_document(&uri).await? else {
            return Ok(Some(Vec::new()));
        };
        let analysis = self
            .analysis_for(&uri, doc.text.clone(), doc.dialect.clone())
            .await?;
        if !analysis.allows_lexical_declaration_advice() {
            let Some(identity) = self
                .resolve_original_declaration_data(item.data.as_ref(), &uri, &doc.text, &analysis)
                .await
            else {
                return Ok(Some(Vec::new()));
            };
            let documents = self.original_declaration_documents(&uri).await?;
            let items = crate::rt::spawn_blocking(move || {
                let inventory = documents
                    .iter()
                    .map(
                        |(uri, source, analysis)| core_type_hierarchy::OriginalHierarchyDocument {
                            uri,
                            source,
                            analysis,
                        },
                    )
                    .collect::<Vec<_>>();
                core_type_hierarchy::related_from_inventory(&identity, &inventory, subtypes)
            })
            .await
            .map_err(|err| jsonrpc::Error {
                code: jsonrpc::ErrorCode::InternalError,
                message: format!("type_hierarchy worker panicked: {err}").into(),
                data: None,
            })?;
            return Ok(Some(self.lift_original_type_hierarchy_items(items).await?));
        }
        Ok(Some(
            self.readonly_logical_hierarchy_walk(&item, subtypes)
                .await?,
        ))
    }

    pub(in super::super) async fn lift_original_type_hierarchy_items(
        &self,
        items: Vec<core_type_hierarchy::TypeHierarchyItem>,
    ) -> DocumentSourceResult<Vec<TypeHierarchyItem>> {
        let mut lifted = Vec::new();
        for item in items {
            let Some(identity) = item.original_declaration.as_ref() else {
                continue;
            };
            let Ok(uri) = identity.uri().parse::<Uri>() else {
                continue;
            };
            let Some(doc) = self.read_document(&uri).await? else {
                continue;
            };
            let analysis = self
                .analysis_for(&uri, doc.text.clone(), doc.dialect)
                .await?;
            let Some(data) = self
                .retain_original_declaration_data(&uri, &doc.text, &analysis, Some(identity))
                .await
            else {
                continue;
            };
            lifted.push(TypeHierarchyItem {
                name: item.name,
                kind: SymbolKind::CLASS,
                tags: None,
                detail: item.detail,
                uri,
                range: lift_lsp_range(item.range),
                selection_range: lift_lsp_range(item.selection_range),
                data: Some(data),
            });
        }
        Ok(lifted)
    }
}
