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

//! Folding and outlines for admitted documents.

use ls_types::{
    DocumentSymbol, DocumentSymbolResponse, FoldingRange, FoldingRangeKind, Position, Range,
    SymbolKind,
};
use tcl_compiler::analyser::AnalysisResult;
use tcl_ide_f5::bigip;
use tcl_ide_symbols::document_symbols::SymbolKind as CoreSymbolKind;
use tcl_ide_symbols::folding::FoldKind;
use tcl_ide_symbols::{document_symbols as core_symbols, folding};

/// Inputs for computing folds directly.
#[derive(Clone, Copy)]
pub enum FoldingInput<'a> {
    BigIp(&'a str),
    Tcl {
        source: &'a str,
        analysis: &'a AnalysisResult,
    },
}

/// Compute folds from a BIG-IP stanza tree or an analysed Tcl document.
#[must_use]
pub fn compute_folding_ranges(input: FoldingInput<'_>) -> Vec<folding::FoldingRange> {
    match input {
        FoldingInput::BigIp(source) => bigip::folding_ranges(source),
        FoldingInput::Tcl { source, analysis } => {
            folding::folding_ranges_with_analysis(source, analysis)
        }
    }
}

/// Inputs for computing an outline once the host selects the document route.
#[derive(Clone, Copy)]
pub enum DocumentSymbolInput<'a> {
    BigIp(&'a str),
    Declaration {
        source: &'a str,
        analysis: &'a AnalysisResult,
    },
    Tcl {
        source: &'a str,
        analysis: &'a AnalysisResult,
    },
}

/// Compute the outline for the admitted source and its selected grammar.
#[must_use]
pub fn compute_document_symbols(
    input: DocumentSymbolInput<'_>,
) -> Vec<core_symbols::DocumentSymbol> {
    match input {
        DocumentSymbolInput::BigIp(source) => bigip::document_symbols(source),
        DocumentSymbolInput::Declaration { source, analysis } => {
            core_symbols::declaration_symbols_from_analysis(source, analysis)
        }
        DocumentSymbolInput::Tcl { source, analysis } => {
            core_symbols::document_symbols_from_analysis(source, analysis)
        }
    }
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
