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

//! Folding, document symbol and formatting requests.

pub mod formatting;

use ls_types::{
    DocumentSymbol, DocumentSymbolParams, DocumentSymbolResponse, FoldingRange, FoldingRangeKind,
    FoldingRangeParams, Position, Range, SymbolKind,
};
use tcl_ide_f5::bigip;
use tcl_ide_names::declaration_outline::is_declaration_document_from_analysis;
use tcl_ide_symbols::document_symbols::SymbolKind as CoreSymbolKind;
use tcl_ide_symbols::folding::FoldKind;
use tcl_ide_symbols::{document_symbols as core_symbols, folding};
use tcl_lsp_session::db_state::DbState;
use tcl_lsp_session::dialect_state::is_bigip_dialect;
use tcl_lsp_session::document_requests::DocumentRequestHost;
use tcl_lsp_session::rt;
use tcl_lsp_session::serve_error::{ServeError, ServeErrorCode, ServeResult};

/// Return folding ranges for the current document.
pub async fn folding_range(
    host: &impl DocumentRequestHost,
    database: &DbState,
    params: FoldingRangeParams,
) -> ServeResult<Option<Vec<FoldingRange>>> {
    let uri = &params.text_document.uri;
    if !host.feature_enabled("folding", uri).await {
        return Ok(None);
    }
    let Some(doc) = host.read_local_document(uri).await? else {
        return Ok(None);
    };
    let worker = if is_bigip_dialect(&doc.dialect) {
        rt::spawn_blocking(move || bigip::folding_ranges(&doc.text))
    } else if let Some(ranges) = database.db_folding_ranges(uri).await {
        return Ok(folding_response(ranges));
    } else {
        let analysis = host.analysis_for(uri, &doc).await?;
        rt::spawn_blocking(move || folding::folding_ranges_with_analysis(&doc.text, &analysis))
    };
    let ranges = worker.await.map_err(|err| ServeError {
        code: ServeErrorCode::InternalError,
        message: format!("folding worker panicked: {err}").into(),
        data: None,
    })?;
    Ok(folding_response(ranges))
}

/// Return the nested outline for the current document.
pub async fn document_symbol(
    host: &impl DocumentRequestHost,
    database: &DbState,
    params: DocumentSymbolParams,
) -> ServeResult<Option<DocumentSymbolResponse>> {
    let uri = &params.text_document.uri;
    if !host.feature_enabled("documentSymbols", uri).await {
        return Ok(None);
    }
    let Some(doc) = host.read_local_document(uri).await? else {
        return Ok(None);
    };
    let worker = if is_bigip_dialect(&doc.dialect) {
        rt::spawn_blocking(move || bigip::document_symbols(&doc.text))
    } else {
        // The current analysis carries declaration grammar overlays from the workspace.
        let analysis = host.analysis_for(uri, &doc).await?;
        if is_declaration_document_from_analysis(&doc.text, &analysis) {
            rt::spawn_blocking(move || {
                core_symbols::declaration_symbols_from_analysis(&doc.text, &analysis)
            })
        } else if let Some(symbols) = database.db_document_symbols(uri).await {
            return Ok(Some(document_symbol_response(symbols)));
        } else {
            rt::spawn_blocking(move || {
                core_symbols::document_symbols_from_analysis(&doc.text, &analysis)
            })
        }
    };
    let symbols = worker.await.map_err(|err| ServeError {
        code: ServeErrorCode::InternalError,
        message: format!("document_symbol worker panicked: {err}").into(),
        data: None,
    })?;
    Ok(Some(document_symbol_response(symbols)))
}

/// Return no folding response when there are no ranges so clients can fall
/// back to indentation folding and sticky scroll.
#[must_use]
pub fn folding_response(ranges: Vec<folding::FoldingRange>) -> Option<Vec<FoldingRange>> {
    if ranges.is_empty() {
        return None;
    }
    Some(ranges.into_iter().map(lift_folding_range).collect())
}

/// Convert an outline to a nested response, including when it is empty.
#[must_use]
pub fn document_symbol_response(
    symbols: Vec<core_symbols::DocumentSymbol>,
) -> DocumentSymbolResponse {
    DocumentSymbolResponse::Nested(symbols.into_iter().map(lift_document_symbol).collect())
}

fn lift_line_range(r: core_symbols::LineRange) -> Range {
    Range {
        start: Position {
            line: r.start_line,
            character: r.start_character,
        },
        end: Position {
            line: r.end_line,
            character: r.end_character,
        },
    }
}

fn lift_symbol_kind(k: CoreSymbolKind) -> SymbolKind {
    match k {
        // A tcltest case has no dedicated LSP kind; it lists as a function.
        CoreSymbolKind::Function | CoreSymbolKind::Test => SymbolKind::FUNCTION,
        CoreSymbolKind::Method => SymbolKind::METHOD,
        CoreSymbolKind::Class => SymbolKind::CLASS,
        CoreSymbolKind::Property => SymbolKind::PROPERTY,
        CoreSymbolKind::Constructor => SymbolKind::CONSTRUCTOR,
        CoreSymbolKind::Namespace => SymbolKind::NAMESPACE,
        CoreSymbolKind::Variable => SymbolKind::VARIABLE,
        // tcltest constraints / custom-match modes.
        CoreSymbolKind::Constant => SymbolKind::CONSTANT,
        CoreSymbolKind::Operator => SymbolKind::OPERATOR,
        CoreSymbolKind::Module => SymbolKind::MODULE,
        CoreSymbolKind::Event => SymbolKind::EVENT,
        CoreSymbolKind::Object => SymbolKind::OBJECT,
    }
}

fn lift_document_symbol(s: core_symbols::DocumentSymbol) -> DocumentSymbol {
    let children = if s.children.is_empty() {
        None
    } else {
        Some(s.children.into_iter().map(lift_document_symbol).collect())
    };
    #[allow(deprecated)] // `deprecated` is required by lsp-types but unused.
    DocumentSymbol {
        name: s.name,
        detail: s.detail,
        kind: lift_symbol_kind(s.kind),
        tags: None,
        deprecated: None,
        range: lift_line_range(s.range),
        selection_range: lift_line_range(s.selection_range),
        children,
    }
}

fn lift_folding_range(r: folding::FoldingRange) -> FoldingRange {
    FoldingRange {
        start_line: r.start_line,
        start_character: None,
        end_line: r.end_line,
        end_character: None,
        kind: Some(match r.kind {
            FoldKind::Region => FoldingRangeKind::Region,
            FoldKind::Comment => FoldingRangeKind::Comment,
        }),
        collapsed_text: None,
    }
}
