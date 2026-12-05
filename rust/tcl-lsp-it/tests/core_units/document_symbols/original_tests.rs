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

use super::*;

fn collect<'a>(symbols: &'a [DocumentSymbol], out: &mut Vec<&'a DocumentSymbol>) {
    for symbol in symbols {
        out.push(symbol);
        collect(&symbol.children, out);
    }
}

#[test]
fn original_vendor_outline_keeps_source_cards_after_reporting_maps_are_erased() {
    super::super::install_surfaces();
    // Implementation contract: naming.vendor.original-source-declaration-consumers
    // docs/design/analysis/name-resolution-proofs/vendor-original-source-declaration-consumers.md
    let source =
        "proc helper {argument} {return $argument}\nproc p\\uD800 {} {}\nwhen HTTP_REQUEST {}\n";
    let analysis = tcl_irules::analyser().analyse(source, "f5-irules");
    let symbols = super::document_symbols_from_analysis(source, &analysis);
    let mut flat = Vec::new();
    collect(&symbols, &mut flat);
    for name in ["helper", r"p\uD800", "HTTP_REQUEST"] {
        let selected = flat
            .iter()
            .find(|symbol| symbol.name == name)
            .unwrap_or_else(|| panic!("{name}: {symbols:?}"));
        assert!(selected.range.start_line <= selected.selection_range.start_line);
        assert!(selected.selection_range.end_line <= selected.range.end_line);
    }
    assert_eq!(
        flat.iter()
            .filter(|symbol| symbol.kind == SymbolKind::Function)
            .count(),
        2
    );
    assert_eq!(
        super::document_symbols_from_analysis(&format!("# displaced\n{source}"), &analysis),
        [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
    );
}

#[test]
fn original_outline_preserves_opaque_declarations_and_canonical_moved_members_without_ui_maps() {
    super::super::install_surfaces();
    let source = "proc p\\uD800 {} {return A}\nproc p\\uD801 {} {return B}\noo::class create C\\uD800 {method m\\uD800 {} {return A}; renamemethod m\\uD800 moved}\noo::class create C\\uD801 {method m\\uD801 {} {return B}}\nset v\\uD800 1\nset v\\uD801 2\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let symbols = super::document_symbols_from_analysis(source, &analysis);
    let mut flat = Vec::new();
    collect(&symbols, &mut flat);
    for (kind, count) in [
        (SymbolKind::Function, 2),
        (SymbolKind::Class, 2),
        (SymbolKind::Method, 2),
        (SymbolKind::Variable, 2),
    ] {
        let matching = flat
            .iter()
            .filter(|symbol| symbol.kind == kind)
            .collect::<Vec<_>>();
        assert_eq!(matching.len(), count, "{kind:?}: {symbols:?}");
        assert_ne!(matching[0].name, matching[1].name);
    }
    assert_eq!(
        super::document_symbols_from_analysis(&format!("{source} "), &analysis),
        [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
    );
}

#[test]
// Implementation contract: naming.core.original-variable-outline-advice
// docs/design/analysis/name-resolution-proofs/original-variable-outline-advice.md
fn original_write_advice_cards_do_not_require_or_donate_storage_symbols() {
    super::super::install_surfaces();
    let source = "set v\\uD800 1\nset v\\uD801 2\nproc p {} {set local 3}\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let symbols = super::document_symbols_from_analysis(source, &analysis);
    let mut flat = Vec::new();
    collect(&symbols, &mut flat);
    let variables = flat
        .iter()
        .filter(|symbol| symbol.kind == SymbolKind::Variable)
        .collect::<Vec<_>>();
    assert_eq!(variables.len(), 2, "{symbols:?}");
    assert_ne!(variables[0].name, variables[1].name);
    assert_eq!(
        super::document_symbols_from_analysis(&format!("# displaced\n{source}"), &analysis),
        [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
    );
}

#[test]
// Implementation contract: naming.core.readonly-member-source-candidates
// docs/design/analysis/name-resolution-proofs/readonly-member-source-candidates.md
fn original_readonly_loop_names_are_outline_cards_without_static_declaration_keys() {
    super::super::install_surfaces();
    let source = "oo::class create C {foreach item {left right} {method $item {} {return body}}}";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let symbols = super::document_symbols_from_analysis(source, &analysis);
    let mut flat = Vec::new();
    collect(&symbols, &mut flat);
    let mut names = flat
        .iter()
        .filter(|symbol| symbol.kind == SymbolKind::Method)
        .map(|symbol| symbol.name.as_str())
        .collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(names, ["left", "right"]);
}

#[test]
fn original_property_outline_keeps_per_name_kinds_and_opaque_redefinitions() {
    super::super::install_surfaces();
    let source = "oo::configurable create C {property p\\uD800 -kind readable q\\uD801 -kind writable; property p\\uD800 -kind readwrite}";
    let analysis = tcl_irules::analyser().analyse(source, "tcl9.0").clone();
    let symbols = super::document_symbols_from_analysis(source, &analysis);
    let mut flat = Vec::new();
    collect(&symbols, &mut flat);
    let properties = flat
        .iter()
        .filter(|symbol| symbol.kind == SymbolKind::Property)
        .collect::<Vec<_>>();
    assert_eq!(properties.len(), 2, "{symbols:?}");
    assert_ne!(properties[0].name, properties[1].name);
    let mut kinds = properties
        .iter()
        .map(|property| property.detail.as_deref().unwrap())
        .collect::<Vec<_>>();
    kinds.sort_unstable();
    assert_eq!(kinds, ["readwrite", "writable"]);
}

#[test]
fn original_outline_groups_qualified_publications_by_typed_namespace_home() {
    super::super::install_surfaces();
    let source = "namespace eval N\\uD800 {}\nnamespace eval N\\uD801 {}\nproc ::N\\uD800::p {} {}\nproc ::N\\uD801::p {} {}\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let symbols = super::document_symbols_from_analysis(source, &analysis);
    assert_eq!(symbols.len(), 2, "{symbols:?}");
    assert_ne!(symbols[0].name, symbols[1].name);
    for namespace in &symbols {
        assert_eq!(namespace.kind, SymbolKind::Namespace);
        assert_eq!(namespace.children.len(), 1);
        assert_eq!(namespace.children[0].name, "p");
    }
}
