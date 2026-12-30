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

use std::fmt::Write as _;
use tcl_ide_symbols::document_symbols::{
    DocumentSymbol, LineRange, SymbolKind, document_symbols_from_analysis,
};

#[path = "fixtures/document_symbols.rs"]
mod document_symbols_fixture;
use document_symbols_fixture::document_symbols;

mod irule_outline;
mod oo_outline;
mod proc_outline;
mod tcltest_symbols;

/// tclsh 8.4 to 9.1 create `::t::a` and `::t::b` here.
#[test]
fn procedures_that_a_literal_loop_creates_are_outlined_in_their_namespace() {
    super::install_surfaces();
    let source = "namespace eval t {}\nforeach p {a b} {\n    proc t::$p {x} {}\n}\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let symbols = document_symbols_from_analysis(source, &analysis);
    let names: Vec<_> = symbols
        .iter()
        .filter(|symbol| symbol.kind == SymbolKind::Namespace)
        .flat_map(|symbol| symbol.children.iter().map(|child| child.name.as_str()))
        .collect();
    assert_eq!(names, ["a", "b"], "{symbols:?}");
}

/// tclsh 8.6 runs nothing of these files (`missing close-bracket`,
/// `missing close-brace`), so the analysis declares nothing past the cut
/// and the outline reads the recovered words. The open-brace row runs
/// under the lenient environment: a release analysis of that document is
/// unavailable as a whole, so no outline can be read from it.
#[test]
fn a_procedure_after_an_unterminated_delimiter_is_outlined_from_its_written_words() {
    super::install_surfaces();
    for (dialect, source, expected) in [
        (
            "tcl8.6",
            "set x [foo\nproc after_bracket {a} {}\n",
            vec!["after_bracket"],
        ),
        (
            "tcl8.6",
            "set a [foo\nset b 2\nset c [bar\nproc after_two {} {}\n",
            vec!["after_two"],
        ),
        (
            "tcl",
            "namespace eval n {\nproc in_open_brace {} {}\n",
            vec!["n", "in_open_brace"],
        ),
        ("tcl8.6", "proc whole {} {}\n", vec!["whole"]),
    ] {
        let analysis = tcl_irules::analyser().analyse(source, dialect);
        let names: Vec<String> = document_symbols_from_analysis(source, &analysis)
            .into_iter()
            .map(|symbol| symbol.name)
            .collect();
        assert_eq!(names, expected, "{dialect} {source:?}");
    }
}

#[test]
fn clay_outline_retains_source_class_and_unchanged_method_sites() {
    super::install_surfaces();
    let source = "clay::define ::Probe {\n  method connect {} {}\n  method use {} {my connect}\n}\n::Probe new\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let symbols = document_symbols_from_analysis(source, &analysis);
    let class = symbols
        .iter()
        .find(|symbol| symbol.kind == SymbolKind::Class)
        .expect("Clay source class in the outline");
    assert_eq!(class.name, "Probe");
    assert_eq!(
        (
            class.selection_range.start_line,
            class.selection_range.start_character,
            class.selection_range.end_line,
            class.selection_range.end_character
        ),
        (0, 13, 0, 20)
    );
    let method = class
        .children
        .iter()
        .find(|symbol| symbol.name == "connect")
        .expect("original unchanged method in the outline");
    assert_eq!(method.kind, SymbolKind::Method);
    assert_eq!(
        (
            method.selection_range.start_line,
            method.selection_range.start_character,
            method.selection_range.end_line,
            method.selection_range.end_character
        ),
        (1, 9, 1, 16)
    );
    assert_eq!(
        class
            .children
            .iter()
            .filter(|symbol| symbol.kind == SymbolKind::Method)
            .count(),
        2
    );
}

#[test]
fn clay_outline_admits_self_dispatch_but_not_rename() {
    super::install_surfaces();
    let source = "clay::define ::Probe {\n  method connect {} {}\n  method use {} {my connect}\n}\n::Probe new\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let environment = tcl_registry::model::ingress::resolve_environment("tcl8.6");
    let profile = environment.analyser_profile();
    let registry = environment.default_context_registry();
    // #1956: a Clay class's `my connect` reaches its TclOO method.
    assert_eq!(
        tcl_ide_nav::definition::definition(source, 2, 20, &analysis)
            .iter()
            .map(|range| range.start_line)
            .collect::<Vec<_>>(),
        [1]
    );
    for (line, column) in [(0, 13), (1, 9), (2, 20)] {
        assert!(tcl_ide_edit::rename::prepare_rename(source, line, column, &analysis).is_none());
        assert_eq!(
            tcl_ide_edit::rename::rename(
                source,
                profile,
                line,
                column,
                "changed",
                crate::rename_host::rename_analysis(&analysis),
                Some(registry.commands().facts())
            ),
            [] as [tcl_ide_edit::rename::TextEdit; 0]
        );
    }
}

fn names(symbols: &[DocumentSymbol]) -> Vec<&str> {
    symbols.iter().map(|s| s.name.as_str()).collect()
}

fn range_contains(outer: LineRange, inner: LineRange) -> bool {
    (outer.start_line, outer.start_character) <= (inner.start_line, inner.start_character)
        && (inner.end_line, inner.end_character) <= (outer.end_line, outer.end_character)
}

#[test]
fn logical_outline_requires_current_complete_source_and_input() {
    super::install_surfaces();
    let source = "proc current {arg} {puts $arg}\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl");
    assert!(analysis.allows_retained_logical_declaration_advice());
    assert_eq!(
        document_symbols_from_analysis(source, &analysis)[0].name,
        "current"
    );
    assert_eq!(
        document_symbols_from_analysis("# shifted\nproc current {arg} {puts $arg}\n", &analysis),
        [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert_eq!(
        document_symbols_from_analysis(source, &missing),
        [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
    );
    let mut stale = analysis.clone();
    stale.body_lexer_config.as_mut().unwrap().strict_quoting =
        !analysis.body_lexer_config.unwrap().strict_quoting;
    assert_eq!(
        document_symbols_from_analysis(source, &stale),
        [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
    );
    let mut foreign = analysis.clone();
    let input = analysis.resolved_input.as_ref().unwrap();
    foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry(),
        input.lexer_config(),
    ));
    assert_eq!(
        document_symbols_from_analysis(source, &foreign),
        [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
    );
}

#[test]
fn symbol_kind_wire_form() {
    super::install_surfaces();
    assert_eq!(SymbolKind::Function.as_str(), "Function");
    assert_eq!(SymbolKind::Method.as_str(), "Method");
    assert_eq!(SymbolKind::Class.as_str(), "Class");
    assert_eq!(SymbolKind::Property.as_str(), "Property");
    assert_eq!(SymbolKind::Constructor.as_str(), "Constructor");
    assert_eq!(SymbolKind::Namespace.as_str(), "Namespace");
    assert_eq!(SymbolKind::Variable.as_str(), "Variable");
    // A test case has no dedicated editor kind — it lists as a function.
    assert_eq!(SymbolKind::Test.as_str(), "Function");
}

/// Flatten a symbol tree (depth-first) into `(name, kind)` pairs.
fn flat(symbols: &[DocumentSymbol]) -> Vec<(String, SymbolKind)> {
    let mut out = Vec::new();
    for s in symbols {
        out.push((s.name.clone(), s.kind));
        out.extend(flat(&s.children));
    }
    out
}

fn find<'a>(symbols: &'a [DocumentSymbol], name: &str) -> Option<&'a DocumentSymbol> {
    for s in symbols {
        if s.name == name {
            return Some(s);
        }
        if let Some(found) = find(&s.children, name) {
            return Some(found);
        }
    }
    None
}

#[test]
fn constructor_selection_range_is_the_keyword_not_the_body() {
    super::install_surfaces();
    // The `constructor`/`destructor` outline symbol's selectionRange must
    // be the keyword span (like a method's name), not the whole body span
    // (issue 184).
    let source = concat!(
        "oo::class create C {\n",
        "    constructor {a} { set x $a }\n",
        "    destructor { cleanup }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let ctor = find(&symbols, "constructor").expect("constructor symbol");
    // The keyword sits at line 1, columns 4..15.
    assert_eq!(ctor.selection_range.start_line, 1);
    assert_eq!(ctor.selection_range.start_character, 4);
    assert_eq!(ctor.selection_range.end_character, 15);
    // The full range strictly contains the (smaller) selection range.
    assert!(range_contains(ctor.range, ctor.selection_range));
    assert_ne!(ctor.range, ctor.selection_range);

    let dtor = find(&symbols, "destructor").expect("destructor symbol");
    assert_eq!(dtor.selection_range.start_line, 2);
    assert_eq!(dtor.selection_range.start_character, 4);
    assert!(range_contains(dtor.range, dtor.selection_range));
    assert_ne!(dtor.range, dtor.selection_range);
}

#[test]
fn nested_proc_inside_namespace_qualified_proc_is_kept() {
    super::install_surfaces();
    // `proc ns::outer {} { proc inner {} {} }` — the inner proc must still
    // appear nested under the outer one, even though the outer proc's body
    // scope is keyed by its qualified name while `proc_def.name` is the
    // bare tail (issue 185).
    let source = "proc ns::outer {} { proc inner {} {} }\n";
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let inner = find(&symbols, "inner").expect("nested inner proc must be listed");
    assert_eq!(inner.kind, SymbolKind::Function);
    // It is a *child* of the outer proc, not a top-level symbol.
    let outer = symbols
        .iter()
        .find(|s| s.name == "outer" || s.name == "ns::outer")
        .expect("outer proc symbol");
    assert!(
        find(&outer.children, "inner").is_some(),
        "inner should be nested under outer"
    );
}

#[test]
fn outline_homes_colon_run_qualified_names_consistently() {
    super::install_surfaces();
    let source = concat!(
        "namespace eval a:::b {}\n",
        "proc a::b::q {} {}\n",
        "proc : {} {}\n",
        "proc ::a:::b {} {}\n",
        "proc foo::: {} {}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let names = flat(&symbols);
    assert!(names.iter().any(|(name, _)| name == "q"), "{names:?}");
    assert!(names.iter().any(|(name, _)| name == ":"), "{names:?}");
    assert!(names.iter().any(|(name, _)| name.is_empty()), "{names:?}");
    let ns = find(&symbols, "a:::b").expect("a:::b namespace");
    assert!(find(&ns.children, "q").is_some(), "{symbols:?}");
}

// tcltest `test` names in the outline.

#[test]
fn tp_imported_test_name_is_a_symbol() {
    super::install_surfaces();
    // TP: after `namespace import ::tcltest::*`, a bare `test` resolves to
    // the tcltest spec and its name becomes a `Test` outline symbol.
    let source = concat!(
        "package require tcltest\n",
        "namespace import ::tcltest::*\n",
        "test my-case-1 {verifies the widget} -body { set x 1 } -result 1\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let sym = find(&symbols, "my-case-1").expect("test name should be a symbol");
    assert_eq!(sym.kind, SymbolKind::Test);
    assert_eq!(sym.detail.as_deref(), Some("verifies the widget"));
}

#[test]
fn tp_qualified_test_name_is_a_symbol() {
    super::install_surfaces();
    // TP: the fully-qualified `tcltest::test` call resolves directly, no
    // import needed.
    let source = concat!(
        "package require tcltest\n",
        "tcltest::test qualified-1 {desc} -body { expr 1 } -result 1\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let names = names(&symbols);
    assert!(names.contains(&"qualified-1"), "got {names:?}");
}

const IRULES: &str = "f5-irules";

/// Assert every symbol range lands inside the document the client holds.
///
/// An outline symbol whose `range.end` addresses a line the client does
/// not have is dropped wholesale by the outline-model sticky-scroll
/// provider — `StickyRange(selectionRange.start, range.end)` fails
/// `TextModel.isValidRange` — while breadcrumbs, which use the same
/// symbols but no such check, keep working.  That asymmetry hides the
/// breakage, so the bound is pinned here.
fn assert_symbol_ranges_in_bounds(source: &str, label: &str) {
    fn walk(symbol: &DocumentSymbol, last_line: u32, label: &str) {
        assert!(
            symbol.range.end_line <= last_line,
            "{label}: symbol {} range ends on line {} but the last line is {last_line}",
            symbol.name,
            symbol.range.end_line,
        );
        assert!(
            symbol.selection_range.end_line <= last_line,
            "{label}: symbol {} selectionRange ends on line {} but the last line is \
                 {last_line}",
            symbol.name,
            symbol.selection_range.end_line,
        );
        for child in &symbol.children {
            walk(child, last_line, label);
        }
    }
    let last_line = u32::try_from(tcl_lexer::LineIndex::new_lsp(source).line_count())
        .expect("line count fits u32")
        - 1;
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert!(!symbols.is_empty(), "{label}: expected outline symbols");
    for symbol in &symbols {
        walk(symbol, last_line, label);
    }
}

mod original_tests;

mod registry_ledger_tests {
    use super::*;

    #[test]
    fn original_registry_outline_uses_sealed_roles_and_names_after_reporting_maps_clear() {
        super::super::install_surfaces();
        // Implementation contract: naming.compiler.original-symbol-declaration-advice
        // docs/design/analysis/name-resolution-proofs/original-symbol-declaration-advice.md
        let source = r"package require tcltest; tcltest::test case\uD800 first -body {} -result {}; tcltest::test case\uD801 second -body {} -result {}";
        let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let symbols = super::document_symbols_from_analysis(source, &analysis);
        assert_eq!(symbols.len(), 2);
        assert_ne!(symbols[0].name, symbols[1].name);
        assert!(symbols.iter().all(|symbol| symbol.kind == SymbolKind::Test));
        assert_eq!(
            super::document_symbols_from_analysis(&format!("# changed\n{source}"), &analysis),
            [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
        );
    }
}
