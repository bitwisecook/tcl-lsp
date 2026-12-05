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

//! Definition and reference locations from captured original source views.

use ls_types::{Location, Position, Uri};
use tcl_ide_model::positions::span_to_range;
use tcl_ide_names::original_source_views::{self, OriginalSourceViewDocument};
use tcl_lexer::{LineIndex, Utf16Col};
use tcl_lsp_session::positions::lift_lsp_range;

/// Resolve a cursor against the supplied physical interpretations and project
/// their declaration and reference spans into ordered, unique locations.
/// Each partial group must contribute an interpretation that owns the cursor.
/// The host revalidates the captured inventory before publishing these locations.
#[must_use]
pub fn original_source_view_locations<'view, 'source: 'view>(
    uri: &Uri,
    source: &str,
    position: Position,
    references: Option<bool>,
    inventory: &'view [OriginalSourceViewDocument<'source>],
    partial_definition_groups: impl IntoIterator<
        Item = impl IntoIterator<Item = &'view OriginalSourceViewDocument<'source>>,
    >,
) -> Option<Vec<Location>> {
    let mut result = Vec::new();

    let offset = LineIndex::new(source).offset_at_utf16(
        position.line,
        Utf16Col::new(position.character),
        source,
    );

    let selected_publications =
        original_source_views::cursor_publications(uri.as_str(), offset, inventory)?;
    for group in partial_definition_groups {
        let selected = group
            .into_iter()
            .filter(|row| selected_publications.contains(row.publication))
            .collect::<Vec<_>>();
        if selected.is_empty()
            || selected.iter().any(|row| {
                row.region.is_none()
                    || original_source_views::region_owns_cursor(row, offset) != Some(true)
            })
        {
            return None;
        }
    }
    for publication in selected_publications {
        let selected = original_source_views::prepare(&publication, offset, inventory)?;
        if references != Some(false) {
            let target = inventory
                .iter()
                .find(|row| row.publication == &selected.publication)?;
            let range = span_to_range(
                target.document.source,
                &LineIndex::new_lsp(target.document.source),
                selected.identity.span(),
            );
            result.push(Location {
                uri: selected.identity.uri().parse().ok()?,
                range: lift_lsp_range(range),
            });
        }
        if references.is_some() {
            for reference in original_source_views::references(&selected, inventory) {
                let caller = inventory
                    .iter()
                    .find(|row| row.publication == &reference.publication)?;
                let range = span_to_range(
                    caller.document.source,
                    &LineIndex::new_lsp(caller.document.source),
                    reference.span,
                );
                result.push(Location {
                    uri: caller.document.uri.parse().ok()?,
                    range: lift_lsp_range(range),
                });
            }
        }
    }
    let mut unique = Vec::new();
    for location in result {
        if !unique.contains(&location) {
            unique.push(location);
        }
    }

    Some(unique)
}
