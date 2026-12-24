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

//! LSP response shapes produced by navigation.

use ls_types::{DocumentSymbolResponse, FoldingRangeKind, Position, SymbolKind};
use tcl_ide_model::positions::LspRange;
use tcl_ide_symbols::document_symbols::{self as core_symbols, SymbolKind as CoreSymbolKind};
use tcl_ide_symbols::folding::{FoldKind, FoldingRange};
use tcl_ide_symbols::selection_range::SelectionRange;
use tcl_lsp_navigation::document_features::{document_symbol_response, folding_response};
use tcl_lsp_navigation::responses::materialise_selection_range;

/// The folding-range lift maps `FoldKind::Comment` to the LSP
/// `Comment` kind and `FoldKind::Region` to `Region`. The
/// `start_character` / `end_character` fields stay `None`
/// because the core provider returns line-only ranges.
#[test]
fn lift_folding_range_preserves_kind_and_lines() {
    let r = FoldingRange {
        start_line: 2,
        end_line: 5,
        kind: FoldKind::Region,
    };
    let comment = FoldingRange {
        start_line: 0,
        end_line: 3,
        kind: FoldKind::Comment,
    };
    let lifted = folding_response(vec![r, comment]).expect("non-empty folding response");
    assert_eq!(lifted.len(), 2);
    assert_eq!(lifted[0].start_line, 2);
    assert_eq!(lifted[0].end_line, 5);
    assert_eq!(lifted[0].kind, Some(FoldingRangeKind::Region));
    assert!(lifted[0].start_character.is_none());
    assert!(lifted[0].end_character.is_none());
    assert_eq!(lifted[1].kind, Some(FoldingRangeKind::Comment));
    assert!(folding_response(Vec::new()).is_none());
}

#[test]
fn lift_symbol_kind_covers_all_variants() {
    let kinds = [
        (CoreSymbolKind::Function, SymbolKind::FUNCTION),
        (CoreSymbolKind::Method, SymbolKind::METHOD),
        (CoreSymbolKind::Class, SymbolKind::CLASS),
        (CoreSymbolKind::Property, SymbolKind::PROPERTY),
        (CoreSymbolKind::Constructor, SymbolKind::CONSTRUCTOR),
        (CoreSymbolKind::Namespace, SymbolKind::NAMESPACE),
        (CoreSymbolKind::Variable, SymbolKind::VARIABLE),
        (CoreSymbolKind::Test, SymbolKind::FUNCTION),
        (CoreSymbolKind::Constant, SymbolKind::CONSTANT),
        (CoreSymbolKind::Operator, SymbolKind::OPERATOR),
        (CoreSymbolKind::Module, SymbolKind::MODULE),
        (CoreSymbolKind::Event, SymbolKind::EVENT),
        (CoreSymbolKind::Object, SymbolKind::OBJECT),
    ];
    let range = core_symbols::LineRange {
        start_line: 0,
        start_character: 0,
        end_line: 0,
        end_character: 1,
    };
    let symbols = kinds
        .iter()
        .map(|&(kind, _)| core_symbols::DocumentSymbol {
            name: "x".to_owned(),
            detail: None,
            kind,
            range,
            selection_range: range,
            children: Vec::new(),
        })
        .collect();
    let DocumentSymbolResponse::Nested(lifted) = document_symbol_response(symbols) else {
        panic!("expected a nested outline");
    };
    assert!(
        lifted
            .into_iter()
            .map(|symbol| symbol.kind)
            .eq(kinds.into_iter().map(|(_, kind)| kind))
    );
}

/// The nested document symbol response preserves the name / detail / kind /
/// range / selection-range fields and recursively lifts
/// children. An empty child list maps to `None` rather than
/// `Some(Vec::new())` so the serialised JSON omits the field
/// entirely (per `#[serde(skip_serializing_if)]` on the LSP
/// type).
#[test]
fn lift_document_symbol_preserves_fields_and_recurses() {
    let inner = core_symbols::DocumentSymbol {
        name: "child".to_owned(),
        detail: None,
        kind: CoreSymbolKind::Variable,
        range: core_symbols::LineRange {
            start_line: 2,
            start_character: 4,
            end_line: 2,
            end_character: 9,
        },
        selection_range: core_symbols::LineRange {
            start_line: 2,
            start_character: 4,
            end_line: 2,
            end_character: 9,
        },
        children: Vec::new(),
    };
    let outer = core_symbols::DocumentSymbol {
        name: "demo".to_owned(),
        detail: Some("()".to_owned()),
        kind: CoreSymbolKind::Function,
        range: core_symbols::LineRange {
            start_line: 0,
            start_character: 0,
            end_line: 4,
            end_character: 1,
        },
        selection_range: core_symbols::LineRange {
            start_line: 0,
            start_character: 5,
            end_line: 0,
            end_character: 9,
        },
        children: vec![inner],
    };

    assert!(matches!(
        document_symbol_response(Vec::new()),
        DocumentSymbolResponse::Nested(symbols) if symbols.is_empty()
    ));
    let DocumentSymbolResponse::Nested(lifted) = document_symbol_response(vec![outer]) else {
        panic!("expected a nested outline");
    };
    let [lifted] = lifted.as_slice() else {
        panic!("expected one top-level symbol");
    };
    assert_eq!(lifted.name, "demo");
    assert_eq!(lifted.detail.as_deref(), Some("()"));
    assert_eq!(lifted.kind, SymbolKind::FUNCTION);
    assert_eq!(
        lifted.range.start,
        Position {
            line: 0,
            character: 0
        }
    );
    assert_eq!(
        lifted.range.end,
        Position {
            line: 4,
            character: 1
        }
    );
    assert_eq!(
        lifted.selection_range.start,
        Position {
            line: 0,
            character: 5
        },
    );
    let kids = lifted
        .children
        .as_deref()
        .expect("non-empty children lift to Some");
    assert_eq!(kids.len(), 1);
    assert_eq!(kids[0].name, "child");
    assert_eq!(kids[0].kind, SymbolKind::VARIABLE);
    assert!(
        kids[0].children.is_none(),
        "leaf symbol's empty children must lift to None",
    );
}

#[test]
fn materialise_selection_range_none_falls_back_to_cursor() {
    // The fallback the handler applies when a position yields no chain:
    // `materialise_selection_range` returns `None` for an empty chain, and
    // the handler substitutes a degenerate range at the cursor so the
    // position is never dropped.
    assert!(materialise_selection_range(&[]).is_none());
}

#[test]
fn materialise_selection_range_refuses_an_unknown_parent() {
    let chain = [SelectionRange {
        range: LspRange {
            start_line: 0,
            start_character: 0,
            end_line: 0,
            end_character: 1,
        },
        parent_index: Some(1),
    }];
    assert!(materialise_selection_range(&chain).is_none());
}
