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

//! LSP selection ranges and linked editing within one document.

use ls_types::{
    LinkedEditingRangeParams, LinkedEditingRanges, Range, SelectionRange, SelectionRangeParams,
};
use tcl_ide_edit::original_command_rename::original_command_prepare_span;
use tcl_ide_nav::linked_editing_range::linked_editing_ranges;
use tcl_ide_symbols::selection_range::selection_range_for_dialect;
use tcl_lsp_session::document_requests::DocumentRequestHost;
use tcl_lsp_session::positions::lift_lsp_range;
use tcl_lsp_session::rt;
use tcl_lsp_session::serve_error::{ServeError, ServeErrorCode, ServeResult};
use tcl_registry::model::ingress::profile_for_dialect;

use crate::responses::materialise_selection_range;

/// Return the declaration and self-call ranges that the editor can edit together.
pub async fn linked_editing_range(
    host: &impl DocumentRequestHost,
    params: LinkedEditingRangeParams,
) -> ServeResult<Option<LinkedEditingRanges>> {
    let document_position = params.text_document_position_params;
    let uri = document_position.text_document.uri;
    if !host.feature_enabled("linkedEditingRange", &uri).await {
        return Ok(None);
    }
    let Some(source) = host.read_local_document(&uri).await? else {
        return Ok(None);
    };
    let analysis = host.analysis_for(&uri, &source).await?;
    let pos = document_position.position;
    let result = rt::spawn_blocking(move || {
        linked_editing_ranges(
            &source.text,
            pos.line,
            pos.character,
            &analysis,
            |document, identity, cursor| {
                original_command_prepare_span(document, identity, cursor).is_ok()
            },
        )
    })
    .await
    .map_err(|err| ServeError {
        code: ServeErrorCode::InternalError,
        message: format!("linked_editing_range worker panicked: {err}").into(),
        data: None,
    })?;
    Ok(result.map(|linked| LinkedEditingRanges {
        ranges: linked.ranges.into_iter().map(lift_lsp_range).collect(),
        word_pattern: Some(linked.word_pattern),
    }))
}

/// Return a nested selection range for each requested position, in request order.
pub async fn selection_range(
    host: &impl DocumentRequestHost,
    params: SelectionRangeParams,
) -> ServeResult<Option<Vec<SelectionRange>>> {
    let uri = params.text_document.uri;
    if !host.feature_enabled("selectionRange", &uri).await {
        return Ok(None);
    }
    let Some(source) = host.read_local_document(&uri).await? else {
        return Ok(None);
    };
    let analysis = host.analysis_for(&uri, &source).await?;
    let positions = params.positions;
    let result = rt::spawn_blocking(move || {
        positions
            .into_iter()
            .map(|pos| {
                let chain = selection_range_for_dialect(
                    &source.text,
                    pos.line,
                    pos.character,
                    Some(&analysis),
                    profile_for_dialect(&source.dialect),
                );
                // An empty chain still needs a range to preserve the cursor-to-result pairing.
                materialise_selection_range(&chain).unwrap_or(SelectionRange {
                    range: Range {
                        start: pos,
                        end: pos,
                    },
                    parent: None,
                })
            })
            .collect()
    })
    .await
    .map_err(|err| ServeError {
        code: ServeErrorCode::InternalError,
        message: format!("selection_range worker panicked: {err}").into(),
        data: None,
    })?;
    Ok(Some(result))
}
