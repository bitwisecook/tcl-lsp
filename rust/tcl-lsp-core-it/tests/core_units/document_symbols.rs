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
use tcl_compiler::analyser::Analyser;
use tcl_lsp_core::document_symbols::{
    DocumentSymbol, LineRange, SymbolKind, document_symbols, document_symbols_from_analysis,
};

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
        let analysis = Analyser::new().analyse(source, dialect);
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
    let analysis = Analyser::new().analyse(source, "tcl8.6");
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
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let environment = tcl_registry::model::ingress::resolve_environment("tcl8.6");
    let profile = environment.analyser_profile();
    let registry = environment.default_context_registry();
    // #1956: a Clay class's `my connect` reaches its TclOO method.
    assert_eq!(
        tcl_lsp_core::definition::definition(source, 2, 20, &analysis)
            .iter()
            .map(|range| range.start_line)
            .collect::<Vec<_>>(),
        [1]
    );
    for (line, column) in [(0, 13), (1, 9), (2, 20)] {
        assert!(tcl_lsp_core::rename::prepare_rename(source, line, column, &analysis).is_none());
        assert_eq!(
            tcl_lsp_core::rename::rename(
                source,
                profile,
                line,
                column,
                "changed",
                &analysis,
                Some(registry.commands())
            ),
            [] as [tcl_lsp_core::rename::TextEdit; 0]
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
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
    assert!(analysis.allows_retained_logical_declaration_advice());
    assert_eq!(
        document_symbols_from_analysis(source, &analysis)[0].name,
        "current"
    );
    assert_eq!(
        document_symbols_from_analysis("# shifted\nproc current {arg} {puts $arg}\n", &analysis),
        [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert_eq!(
        document_symbols_from_analysis(source, &missing),
        [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
    );
    let mut stale = analysis.clone();
    stale.body_lexer_config.as_mut().unwrap().strict_quoting =
        !analysis.body_lexer_config.unwrap().strict_quoting;
    assert_eq!(
        document_symbols_from_analysis(source, &stale),
        [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
    );
    let mut foreign = analysis.clone();
    let input = analysis.resolved_input.as_ref().unwrap();
    foreign.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry(),
        input.lexer_config(),
    ));
    assert_eq!(
        document_symbols_from_analysis(source, &foreign),
        [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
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

#[test]
fn tp_legacy_positional_test_name_is_a_symbol() {
    super::install_surfaces();
    // TP: the legacy positional form `test name desc body result` also
    // names a test case.
    let source = concat!(
        "package require tcltest\n",
        "tcltest::test legacy-1 {desc} { set x 1 } 1\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let names = names(&symbols);
    assert!(names.contains(&"legacy-1"), "got {names:?}");
}

#[test]
fn tp_constant_var_test_name_resolves_via_propagation() {
    super::install_surfaces();
    // TP: a test name given as a *constant* `$var` is resolved through the
    // constant-propagation lattice, not recorded as the literal `$name`.
    let source = concat!(
        "package require tcltest\n",
        "set name resolved-1.1\n",
        "tcltest::test $name {desc} -body { set x 1 } -result 1\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let names = names(&symbols);
    assert!(
        names.contains(&"resolved-1.1"),
        "constant-propagated name expected, got {names:?}"
    );
    assert!(
        !names.contains(&"$name"),
        "the raw substitution text must never be recorded, got {names:?}"
    );
}

#[test]
fn fn_guard_dynamic_test_name_is_not_recorded() {
    super::install_surfaces();
    // FN-guard / TN: a genuinely dynamic name (no known constant value)
    // must be skipped, not recorded as the literal substitution text.
    let source = concat!(
        "package require tcltest\n",
        "tcltest::test $undefined {desc} -body { set x 1 } -result 1\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let names = names(&symbols);
    assert!(
        !names
            .iter()
            .any(|n| n.contains("undefined") || n.contains('$')),
        "dynamic test name must not appear, got {names:?}"
    );
}

#[test]
fn fp_guard_bare_test_without_tcltest_is_not_a_symbol() {
    super::install_surfaces();
    // FP-guard: a bare `test` with no tcltest import is an ordinary unknown
    // user command, not a tcltest case — it must NOT list as a symbol.
    let source = "test not-a-tcltest-case {desc} { set x 1 } 1\n";
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let names = names(&symbols);
    assert!(
        !names.contains(&"not-a-tcltest-case"),
        "un-imported `test` must not produce a symbol, got {names:?}"
    );
}

#[test]
fn tn_variable_named_test_is_not_a_test_symbol() {
    super::install_surfaces();
    // TN: `set test 5` defines a *variable* named `test`; it must list as a
    // Variable, never as a Test case.
    let source = "set test 5\n";
    let kinds = flat(&document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    ));
    assert!(
        kinds
            .iter()
            .any(|(n, k)| n == "test" && *k == SymbolKind::Variable),
        "expected a Variable named test, got {kinds:?}"
    );
    assert!(
        !kinds.iter().any(|(_, k)| *k == SymbolKind::Test),
        "no Test symbol expected, got {kinds:?}"
    );
}

#[test]
fn tn_plain_proc_file_has_no_test_symbols() {
    super::install_surfaces();
    // TN: a file with only a proc yields no Test symbols at all.
    let kinds = flat(&document_symbols(
        "proc greet {} { return 1 }\n",
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    ));
    assert!(
        !kinds.iter().any(|(_, k)| *k == SymbolKind::Test),
        "plain proc file must have no Test symbols, got {kinds:?}"
    );
}

#[test]
fn tp_test_inside_namespace_eval_nests_under_it() {
    super::install_surfaces();
    // TP: a test defined inside `namespace eval` nests under the namespace
    // symbol, mirroring how procs nest.
    let source = concat!(
        "package require tcltest\n",
        "namespace eval suite {\n",
        "    tcltest::test suite-1 {desc} -body { set x 1 } -result 1\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let ns = find(&symbols, "suite").expect("namespace symbol");
    assert_eq!(ns.kind, SymbolKind::Namespace);
    assert!(
        ns.children
            .iter()
            .any(|c| c.name == "suite-1" && c.kind == SymbolKind::Test),
        "test should nest under the namespace: {:?}",
        ns.children
    );
}

#[test]
fn fp_guard_local_proc_named_test_shadows_imported_definer() {
    super::install_surfaces();
    // FP-guard: a user `proc test` shadows the imported
    // `::tcltest::test` under Tcl's command resolution, so bare `test`
    // calls invoke the local proc, not the definer — they must not be
    // recorded as tcltest test cases.  The proc itself still lists.
    let source = concat!(
        "package require tcltest\n",
        "namespace import ::tcltest::*\n",
        "proc test {args} {}\n",
        "test not-a-case\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let kinds = flat(&symbols);
    assert!(
        kinds.contains(&("test".to_string(), SymbolKind::Function)),
        "the local proc test should list as a Function: {kinds:?}"
    );
    assert!(
        !kinds.iter().any(|(n, _)| n == "not-a-case"),
        "a shadowed local call must not be a test symbol: {kinds:?}"
    );
    assert!(
        !kinds.iter().any(|(_, k)| *k == SymbolKind::Test),
        "no Test symbol expected when the definer is shadowed: {kinds:?}"
    );
}

#[test]
fn tp_qualified_test_still_records_when_local_proc_shadows_bare_name() {
    super::install_surfaces();
    // TP companion: a local `proc test` shadows only the *bare* name; an
    // explicit `tcltest::test` call is unaffected and still records.
    let source = concat!(
        "package require tcltest\n",
        "namespace import ::tcltest::*\n",
        "proc test {args} {}\n",
        "tcltest::test real-1 {desc} -body { set x 1 } -result 1\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let names = names(&symbols);
    assert!(
        names.contains(&"real-1"),
        "qualified test should record: {names:?}"
    );
}

#[test]
fn tp_test_constraint_setter_is_a_constant_symbol() {
    super::install_surfaces();
    // TP: `testConstraint NAME value` (setter) defines a constraint symbol,
    // filed under the Constant kind with the condition as detail.
    let source = concat!(
        "package require tcltest\n",
        "namespace import ::tcltest::*\n",
        "testConstraint needsRoot 1\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let sym = find(&symbols, "needsRoot").expect("constraint should be a symbol");
    assert_eq!(sym.kind, SymbolKind::Constant);
    assert_eq!(sym.detail.as_deref(), Some("1"));
}

#[test]
fn fp_guard_test_constraint_getter_is_not_a_symbol() {
    super::install_surfaces();
    // FP-guard: the one-arg `testConstraint NAME` getter only *reads* the
    // constraint, so it must not produce an outline symbol.
    let source = concat!(
        "package require tcltest\n",
        "namespace import ::tcltest::*\n",
        "testConstraint needsRoot\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let names = names(&symbols);
    assert!(
        !names.contains(&"needsRoot"),
        "constraint getter must not define a symbol, got {names:?}"
    );
}

#[test]
fn tp_custom_match_is_an_operator_symbol() {
    super::install_surfaces();
    // TP: `customMatch MODE command` defines a match-mode symbol, filed
    // under the Operator kind with the backing command as detail.
    let source = concat!(
        "package require tcltest\n",
        "tcltest::customMatch dictMatch ::my::dictComparer\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let sym = find(&symbols, "dictMatch").expect("match mode should be a symbol");
    assert_eq!(sym.kind, SymbolKind::Operator);
    assert_eq!(sym.detail.as_deref(), Some("::my::dictComparer"));
}

#[test]
fn tp_constraint_matcher_test_distinct_kinds() {
    super::install_surfaces();
    // TP: the three tcltest definers each land under a distinct kind in the
    // same file.
    let source = concat!(
        "package require tcltest\n",
        "namespace import ::tcltest::*\n",
        "testConstraint slow 1\n",
        "customMatch approx ::approxEq\n",
        "test t-1 {desc} -body { set x 1 } -result 1\n",
    );
    let kinds = flat(&document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    ));
    assert!(
        kinds.contains(&("slow".to_string(), SymbolKind::Constant)),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&("approx".to_string(), SymbolKind::Operator)),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&("t-1".to_string(), SymbolKind::Test)),
        "{kinds:?}"
    );
}

#[test]
fn tp_multiple_tests_each_listed() {
    super::install_surfaces();
    // TP: every test case in a suite is listed independently.
    let source = concat!(
        "package require tcltest\n",
        "namespace import ::tcltest::*\n",
        "test alpha-1 {a} -body { set x 1 } -result 1\n",
        "test beta-2 {b} -body { set y 2 } -result 2\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let names = names(&symbols);
    assert!(names.contains(&"alpha-1"), "got {names:?}");
    assert!(names.contains(&"beta-2"), "got {names:?}");
}

#[test]
fn empty_source_yields_no_symbols() {
    super::install_surfaces();
    assert_eq!(
        document_symbols(
            "",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
        ),
        [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
    );
}

#[test]
fn single_proc_emits_function_symbol() {
    super::install_surfaces();
    let source = "proc greet {name} {\n    puts \"Hello $name\"\n}\n";
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(symbols.len(), 1);
    assert_eq!(symbols[0].name, "greet");
    assert_eq!(symbols[0].kind, SymbolKind::Function);
    assert_eq!(symbols[0].detail.as_deref(), Some("(name)"));
}

#[test]
fn proc_with_default_param_renders_brace_form() {
    super::install_surfaces();
    let source = "proc greet {name {greeting Hello}} {\n    puts \"$greeting $name\"\n}\n";
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(symbols.len(), 1);
    assert_eq!(
        symbols[0].detail.as_deref(),
        Some("(name {greeting Hello})")
    );
}

#[test]
fn midword_quote_in_unterminated_bracket_still_recovers_tail() {
    super::install_surfaces();
    // `[foo abc"` — the `"` is mid-word, an ordinary literal, so the
    // following line is a genuine command-break that must still recover.
    // The `"` toggles the command-substitution `in_quotes` counter, so
    // the E201 recovery ghost `]` only closes the bracket because a
    // recovery ghost is an unconditional closer.
    let source = "set x [foo abc\"\nproc recovered_after_midword {} {}\n";
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert!(
        names(&symbols).contains(&"recovered_after_midword"),
        "tail proc not recovered: {:?}",
        names(&symbols)
    );
}

#[test]
fn multiple_procs_emit_one_symbol_each() {
    super::install_surfaces();
    let source = "proc foo {} { return 1 }\nproc bar {} { return 2 }\n";
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let mut got = names(&symbols);
    got.sort_unstable();
    assert_eq!(got, vec!["bar", "foo"]);
}

#[test]
fn proc_with_no_params_renders_empty_parens() {
    super::install_surfaces();
    let symbols = document_symbols(
        "proc nop {} { return }\n",
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(symbols.len(), 1);
    assert_eq!(symbols[0].detail.as_deref(), Some("()"));
}

/// `scope_symbols`/`proc_symbol` recurse once per nested namespace/proc
/// scope, capped by `MAX_SCOPE_WALK_DEPTH` (`crate::lib`). A `Scope`
/// tree built by the real analyser can never exceed its own
/// `MAX_BODY_DEPTH` (256 when this was written; derived from a stack
/// budget), so this exercises deep-but-valid
/// nesting rather than this crate's own cap tripping — that cap is
/// defence-in-depth against a scope tree built/received some other way.
///
/// `namespace eval` nesting costs meaningfully more native stack per
/// level than `if`-nesting does (empirically: 300 levels overflows
/// `cargo test`'s bare ~2 MiB per-test default, unlike the 2000-level
/// `if` case elsewhere in this codebase) — so, like
/// `tcl-compiler`'s own `deeply_nested_if_survives_full_optimiser_pipeline`,
/// this spawns its own production-sized (64 MiB) thread rather than
/// asserting on the test harness's thread directly; every real
/// consumer already wraps analysis in one.
/// The assertion is that this returns at all, not what it returns.
#[test]
fn deeply_nested_namespaces_produce_a_symbol_tree() {
    super::install_surfaces();
    const DEPTH: usize = 300;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    let mut source = String::new();
    for i in 0..DEPTH {
        let _ = writeln!(source, "namespace eval ns{i} {{");
    }
    source.push_str("proc leaf {} { return 1 }\n");
    for _ in 0..DEPTH {
        source.push_str("}\n");
    }
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let symbols = document_symbols(
                &source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
            assert_ne!(
                symbols,
                [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn proc_symbol_range_contains_selection_range() {
    super::install_surfaces();
    let source = "proc greet {name} {\n    puts \"Hello $name\"\n}\n";
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(symbols.len(), 1);
    let proc = &symbols[0];
    assert!(
        range_contains(proc.range, proc.selection_range),
        "range {:?} must contain selection {:?}",
        proc.range,
        proc.selection_range,
    );
}

#[test]
fn namespace_eval_nests_inner_proc() {
    super::install_surfaces();
    let source = concat!(
        "namespace eval myns {\n",
        "    proc helper {} {\n",
        "        return 1\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(symbols.len(), 1);
    let ns = &symbols[0];
    assert_eq!(ns.name, "myns");
    assert_eq!(ns.kind, SymbolKind::Namespace);
    assert_eq!(ns.children.len(), 1);
    assert_eq!(ns.children[0].name, "helper");
    assert_eq!(ns.children[0].kind, SymbolKind::Function);
}

#[test]
fn nested_namespaces_recurse_two_levels() {
    super::install_surfaces();
    let source = concat!(
        "namespace eval outer {\n",
        "    namespace eval inner {\n",
        "        proc deep {} { return }\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(symbols.len(), 1);
    let outer = &symbols[0];
    assert_eq!(outer.name, "outer");
    let inner: Vec<&DocumentSymbol> = outer
        .children
        .iter()
        .filter(|c| c.name == "inner")
        .collect();
    assert_eq!(inner.len(), 1);
    let deep: Vec<&DocumentSymbol> = inner[0]
        .children
        .iter()
        .filter(|c| c.name == "deep")
        .collect();
    assert_eq!(deep.len(), 1);
}

#[test]
fn global_set_emits_variable_symbol() {
    super::install_surfaces();
    let symbols = document_symbols(
        "set myvar 42\n",
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let vars: Vec<&DocumentSymbol> = symbols
        .iter()
        .filter(|s| s.kind == SymbolKind::Variable)
        .collect();
    assert!(!vars.is_empty(), "expected at least one variable symbol");
    assert!(vars.iter().any(|s| s.name == "myvar"));
}

#[test]
fn oo_class_emits_class_symbol_with_method_children() {
    super::install_surfaces();
    let source = concat!(
        "oo::class create Dog {\n",
        "    method bark {} { return \"woof\" }\n",
        "    method fetch {item} { return $item }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(symbols.len(), 1);
    let cls = &symbols[0];
    assert_eq!(cls.name, "Dog");
    assert_eq!(cls.kind, SymbolKind::Class);
    let method_names: Vec<&str> = cls
        .children
        .iter()
        .filter(|c| c.kind == SymbolKind::Method)
        .map(|c| c.name.as_str())
        .collect();
    assert!(method_names.contains(&"bark"));
    assert!(method_names.contains(&"fetch"));
}

#[test]
fn oo_literal_foreach_installed_methods_appear_in_the_outline() {
    super::install_surfaces();
    // A literal `foreach`-installed member's *name* is
    // statically knowable even though its signature is not, so it must
    // still show up in `documentSymbol` alongside an ordinary method.
    let source = concat!(
        "oo::class create Widget {\n",
        "    foreach m {alpha beta gamma} {\n",
        "        method $m {args} { return $args }\n",
        "    }\n",
        "    method fetch {item} { return $item }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let cls = &symbols[0];
    let method_names: Vec<&str> = cls
        .children
        .iter()
        .filter(|c| c.kind == SymbolKind::Method)
        .map(|c| c.name.as_str())
        .collect();
    for name in ["alpha", "beta", "gamma", "fetch"] {
        assert!(method_names.contains(&name), "{method_names:?}");
    }
}

#[test]
fn oo_class_constructor_emits_constructor_symbol() {
    super::install_surfaces();
    let source = concat!(
        "oo::class create Dog {\n",
        "    constructor {name} { set n $name }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let cls = &symbols[0];
    let ctor: Vec<&DocumentSymbol> = cls
        .children
        .iter()
        .filter(|c| c.kind == SymbolKind::Constructor)
        .collect();
    assert_eq!(ctor.len(), 1);
    assert_eq!(ctor[0].name, "constructor");
    let detail = ctor[0].detail.as_deref().unwrap_or("");
    assert!(
        detail.contains("(name)"),
        "expected constructor detail to contain '(name)', got {detail:?}",
    );
}

#[test]
fn oo_configurable_property_emits_property_symbol() {
    super::install_surfaces();
    // These declarations use the independently selected Tcl 9 source
    // grammar; the C8.6 refusal is asserted separately below.
    let source = concat!(
        "oo::configurable create Point {\n",
        "    property x y\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let cls = &symbols[0];
    let prop_names: Vec<&str> = cls
        .children
        .iter()
        .filter(|c| c.kind == SymbolKind::Property)
        .map(|c| c.name.as_str())
        .collect();
    assert!(prop_names.contains(&"x"), "expected property x");
    assert!(prop_names.contains(&"y"), "expected property y");
}

#[test]
fn original_outline_does_not_borrow_tcl9_member_roles_under_tcl86() {
    super::install_surfaces();
    // docs/design/analysis/name-resolution-proofs/tcloo-configurable-bootstrap-definition-path.md

    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    // Native stock configurable availability is independently recorded by
    // naming.tcloo.configurable-bootstrap-definition-path; this test binds
    // the unavailable source factory/header and outline refusal only.
    for (source, method_name) in [
        (
            "oo::class create C {classmethod count {} {return 0}}",
            Some("count"),
        ),
        ("oo::configurable create C {property x y}", None),
    ] {
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
        let symbols = document_symbols_from_analysis(source, &analysis);
        assert!(
            symbols
                .iter()
                .flat_map(|symbol| &symbol.children)
                .all(|child| child.kind != SymbolKind::Property
                    && method_name != Some(child.name.as_str())),
            "unsupported source grammar must not recover UI member labels: {symbols:?}"
        );
    }
}

#[test]
fn oo_class_detail_lists_superclass() {
    super::install_surfaces();
    let source = concat!("oo::class create Dog {\n", "    superclass Animal\n", "}\n",);
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let detail = symbols[0].detail.as_deref().unwrap_or("");
    assert!(
        detail.contains(": Animal"),
        "expected superclass in detail, got {detail:?}",
    );
}

#[test]
fn oo_class_detail_lists_non_default_metaclass() {
    super::install_surfaces();
    let source = concat!(
        "oo::abstract create Shape {\n",
        "    method area {} {}\n",
        "}\n",
    );
    // tclsh 8.6: invalid command name "oo::abstract"; 9.0 creates ::Shape.
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let detail = symbols[0].detail.as_deref().unwrap_or("");
    assert!(
        detail.contains("oo::abstract"),
        "expected metaclass in detail, got {detail:?}",
    );
}

#[test]
fn oo_classmethod_detail_lists_classmethod_keyword() {
    super::install_surfaces();
    // These declarations use the independently selected Tcl 9 source
    // grammar; the C8.6 refusal is asserted separately below.
    let source = concat!(
        "oo::class create Counter {\n",
        "    classmethod count {} { return 0 }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let cls = &symbols[0];
    let method = cls
        .children
        .iter()
        .find(|c| c.name == "count")
        .expect("expected classmethod 'count'");
    let detail = method.detail.as_deref().unwrap_or("");
    assert!(
        detail.contains("classmethod"),
        "expected 'classmethod' in detail, got {detail:?}",
    );
}

#[test]
fn oo_self_block_form_emits_class_side_method_symbols() {
    super::install_surfaces();
    // TP. `self { method … }` is `self method …` spelled as
    // a block; both declare a method on the class *object*. Oracle
    // (tclsh 9.0.4 / 8.6.16, identical):
    //   oo::class create ::C { self { method make {n} {…} } }
    //   ::C make 7               -> made-7
    //   info object methods ::C  -> make      (class-object side)
    //   info class methods ::C   -> {}        (instance side untouched)
    // Only the prefix spelling reached the outline before the fix.
    for source in [
        concat!(
            "oo::class create Counter {\n",
            "    self {\n",
            "        method make {n} { return $n }\n",
            "        method reset {} { return 0 }\n",
            "    }\n",
            "    method tick {} { return 1 }\n",
            "}\n",
        ),
        concat!(
            "oo::class create Counter {}\n",
            "oo::define Counter {\n",
            "    self {\n",
            "        method make {n} { return $n }\n",
            "        method reset {} { return 0 }\n",
            "    }\n",
            "    method tick {} { return 1 }\n",
            "}\n",
        ),
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            let symbols = document_symbols(
                source,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            let cls = &symbols[0];
            let make = cls
                .children
                .iter()
                .find(|c| c.name == "make")
                .unwrap_or_else(|| panic!("expected `make` in outline for {dialect}"));
            assert_eq!(make.kind, SymbolKind::Method);
            assert_eq!(
                make.detail.as_deref(),
                Some("classmethod (n)"),
                "block-form `self method` must carry the same detail the \
                     prefix form does",
            );
            assert!(
                cls.children.iter().any(|c| c.name == "reset"),
                "every member of the block must be emitted, not just the first",
            );
            // The plain instance method alongside it is untouched.
            let tick = cls
                .children
                .iter()
                .find(|c| c.name == "tick")
                .expect("expected instance method `tick`");
            assert_eq!(tick.detail.as_deref(), Some("()"));
        }
    }
}

#[test]
fn oo_self_block_method_selection_range_covers_the_inner_name() {
    super::install_surfaces();
    // The symbol must select the member's own name word inside the block,
    // not the enclosing `self` keyword — otherwise the outline jump lands
    // on the wrapper.
    let source = concat!(
        "oo::class create Counter {\n",
        "    self {\n",
        "        method make {n} { return $n }\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let make = symbols[0]
        .children
        .iter()
        .find(|c| c.name == "make")
        .expect("expected `make`");
    // Line 2 (0-based): `        method make {n} { return $n }`.
    assert_eq!(make.selection_range.start_line, 2);
    assert_eq!(make.selection_range.start_character, 15);
    assert_eq!(make.selection_range.end_character, 19);
}

#[test]
fn self_introspection_call_in_a_method_body_emits_no_symbol() {
    super::install_surfaces();
    // TN. A `self` *introspection* call inside a method body
    // is not a definer member at all; it must contribute nothing to the
    // outline. (`self class` there is an ordinary command substitution —
    // tclsh returns the defining class, it declares nothing.)
    let source = concat!(
        "oo::class create Counter {\n",
        "    method whoami {} {\n",
        "        set c [self class]\n",
        "        return [self object]\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let names: Vec<&str> = symbols[0]
        .children
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["whoami"],
        "only the method itself is a symbol; `self class`/`self object` are not",
    );
}

#[test]
fn oo_self_block_deleted_member_is_not_in_the_outline() {
    super::install_surfaces();
    // A member the same block goes on to delete must
    // not appear in the outline — a stale entry navigates to a name the
    // interpreter does not have. Oracle (tclsh 9.0.4 / 8.6.16, identical):
    //   oo::class create ::C1 {
    //       self { method gone {} {…} ; method kept {} {…} ; deletemethod gone }
    //   }
    //   info object methods ::C1  ->  kept
    //   ::C1 gone                 ->  unknown method "gone"
    let source = concat!(
        "oo::class create Counter {\n",
        "    self {\n",
        "        method gone {} { return 1 }\n",
        "        method kept {} { return 2 }\n",
        "        deletemethod gone\n",
        "    }\n",
        "}\n",
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        let symbols = document_symbols(
            source,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        let names: Vec<&str> = symbols[0]
            .children
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, ["kept"], "{dialect}: stale member in outline");
    }
}

#[test]
fn oo_self_block_non_destructive_reference_keeps_the_member_listed() {
    super::install_surfaces();
    // TN for the same mechanism: `export` / `unexport` / `filter` name a
    // method without removing it, so the member stays in the outline.
    // Oracle: `self { method a {} {…} ; unexport a ; export a }` leaves
    // `info object methods ::A` -> a, and `::A a` -> 1.
    let source = concat!(
        "oo::class create Counter {\n",
        "    self {\n",
        "        method a {} { return 1 }\n",
        "        unexport a\n",
        "        export a\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    assert!(
        symbols[0].children.iter().any(|c| c.name == "a"),
        "export/unexport must not drop the outline entry",
    );
}

#[test]
fn oo_unwrapped_deleted_member_is_not_in_the_outline() {
    super::install_surfaces();
    // TP, and the user-visible symptom: an *unwrapped*
    // `deletemethod` (no `self` / `private` wrapper) really removes the
    // method, so a retained outline entry navigates to a name the
    // interpreter does not have. Oracle (tclsh 9.0.4 / 8.6.14, identical):
    //   oo::class create ::I1 { method gone {} {…}; method kept {} {…}
    //                           deletemethod gone }
    //   info class methods ::I1  ->  kept
    //   oo::class create ::I4 { method gone {} {…}; method kept {} {…} }
    //   oo::define ::I4 { deletemethod gone }
    //   info class methods ::I4  ->  kept
    for source in [
        concat!(
            "oo::class create Counter {\n",
            "    method gone {} { return 1 }\n",
            "    method kept {} { return 2 }\n",
            "    deletemethod gone\n",
            "}\n",
        ),
        concat!(
            "oo::class create Counter {\n",
            "    method gone {} { return 1 }\n",
            "    method kept {} { return 2 }\n",
            "}\n",
            "oo::define Counter {\n",
            "    deletemethod gone\n",
            "}\n",
        ),
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            let symbols = document_symbols(
                source,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            let names: Vec<&str> = symbols[0]
                .children
                .iter()
                .map(|c| c.name.as_str())
                .collect();
            assert_eq!(names, ["kept"], "{dialect}: stale member in outline");
        }
    }
}

#[test]
fn oo_unwrapped_renamed_member_is_listed_under_its_new_name() {
    super::install_surfaces();
    // `renamemethod old new`
    // is a move: `old` goes and `new` takes its place as a fully navigable
    // outline entry. Oracle, byte-identical on tclsh 9.0.4 and 8.6.14:
    //   oo::class create ::I3 { method old {} {return o}; renamemethod old new }
    //   info class methods ::I3        ->  new     ; ::I3 old -> unknown method
    //   info class definition ::I3 new ->  {} { return o }
    //   [::I3 new] new                 ->  o
    let source = concat!(
        "oo::class create Counter {\n",
        "    method old {} { return 1 }\n",
        "    method kept {} { return 2 }\n",
        "    renamemethod old new\n",
        "}\n",
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        let members = &document_symbols(
            source,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        )[0]
        .children;
        let mut names: Vec<&str> = members.iter().map(|c| c.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["kept", "new"], "{dialect}");
        // The entry's selection range is the `renamemethod` destination
        // word — the only place `new` is written — so clicking the outline
        // row lands on a real token rather than on the old declaration.
        let new_entry = members
            .iter()
            .find(|c| c.name == "new")
            .expect("`new` listed");
        let line = new_entry.selection_range.start_line as usize;
        assert!(
            source
                .lines()
                .nth(line)
                .is_some_and(|l| l.contains("renamemethod")),
            "{dialect}: selection range should sit on the renamemethod word, got line {line}",
        );
    }
}

#[test]
fn oo_unwrapped_deletemethod_leaves_the_class_side_member_listed() {
    super::install_surfaces();
    // TN. The unwrapped word is instance-scoped, so a
    // class-object-side member of the same name keeps its outline entry.
    let source = concat!(
        "oo::class create Counter {\n",
        "    self {\n",
        "        method cm {} { return 1 }\n",
        "    }\n",
        "}\n",
        "oo::define Counter {\n",
        "    deletemethod cm\n",
        "}\n",
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert!(
            document_symbols(
                source,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile()
            )[0]
            .children
            .iter()
            .any(|c| c.name == "cm"),
            "{dialect}: an unwrapped delete must not reach the class side",
        );
    }
}

#[test]
fn oo_self_scoped_unexport_keeps_both_same_named_members_listed() {
    super::install_surfaces();
    // TN at the outline level. Side-scoping the visibility
    // flip must not disturb which members are *listed*: the class-side and
    // instance-side `m` are separate members and both stay in the outline.
    let source = concat!(
        "oo::class create Counter {\n",
        "    method m {} { return 1 }\n",
        "    self {\n",
        "        method m {} { return 2 }\n",
        "        unexport m\n",
        "    }\n",
        "}\n",
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        let symbols = document_symbols(
            source,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        let details: Vec<Option<&str>> = symbols[0]
            .children
            .iter()
            .filter(|c| c.name == "m")
            .map(|c| c.detail.as_deref())
            .collect();
        assert_eq!(
            details.len(),
            2,
            "{dialect}: both sides' `m` must stay listed, got {details:?}",
        );
        assert!(details.contains(&Some("()")), "{dialect}: {details:?}");
        assert!(
            details.contains(&Some("classmethod ()")),
            "{dialect}: {details:?}",
        );
    }
}

#[test]
fn oo_private_block_form_emits_instance_method_symbols() {
    super::install_surfaces();
    // The symmetric half: `private` is the other registry member
    // marked wrapper-with-block-body, so the same normalisation gives it
    // the outline node the prefix form gets.
    let source = concat!(
        "oo::class create Counter {\n",
        "    private {\n",
        "        method secret {k} { return $k }\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let secret = symbols[0]
        .children
        .iter()
        .find(|c| c.name == "secret")
        .expect("expected private method `secret` in the outline");
    assert_eq!(secret.kind, SymbolKind::Method);
    assert_eq!(secret.detail.as_deref(), Some("(k)"));
}

/// `namespace eval`'s `selectionRange` is its name word, not its whole
/// body — picking the namespace in the outline must select the name, not
/// the entire block.
#[test]
fn namespace_selection_range_is_the_name_word() {
    super::install_surfaces();
    let source = concat!(
        "# lead-in\n",
        "namespace eval ::myns {\n",
        "    proc helper {} {\n",
        "        return 1\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let ns = find(&symbols, "::myns").expect("namespace symbol");
    assert_eq!(
        (
            ns.selection_range.start_line,
            ns.selection_range.start_character,
            ns.selection_range.end_line,
            ns.selection_range.end_character,
        ),
        (1, 15, 1, 21),
        "selectionRange must span exactly `::myns`, got {:?}",
        ns.selection_range,
    );
    assert_ne!(
        ns.selection_range, ns.range,
        "selectionRange must narrow to the name, not repeat the range",
    );
    assert!(
        range_contains(ns.range, ns.selection_range),
        "range {:?} must contain selection {:?}",
        ns.range,
        ns.selection_range,
    );
    // `range` covers the name *and* the body — it starts at the name word
    // (before the body's opening brace) and ends where the body does.
    assert_eq!(ns.range.start_line, 1);
    assert_eq!(ns.range.start_character, 15);
    assert_eq!(ns.range.end_line, 5);
}

/// The containment invariant must hold at every nesting depth, not just
/// for a top-level namespace.
#[test]
fn nested_namespace_selection_ranges_stay_inside_their_ranges() {
    super::install_surfaces();
    fn check(symbols: &[DocumentSymbol]) {
        for sym in symbols {
            assert!(
                range_contains(sym.range, sym.selection_range),
                "{}: range {:?} must contain selection {:?}",
                sym.name,
                sym.range,
                sym.selection_range,
            );
            check(&sym.children);
        }
    }
    let source = concat!(
        "namespace eval outer {\n",
        "    namespace eval inner {\n",
        "        proc deep {} { return }\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    check(&symbols);
    let outer = find(&symbols, "outer").expect("outer namespace");
    assert_eq!(
        (
            outer.selection_range.start_line,
            outer.selection_range.start_character,
            outer.selection_range.end_character,
        ),
        (0, 15, 20),
        "{:?}",
        outer.selection_range,
    );
    let inner = find(&symbols, "inner").expect("inner namespace");
    assert_eq!(
        (
            inner.selection_range.start_line,
            inner.selection_range.start_character,
            inner.selection_range.end_character,
        ),
        (1, 19, 24),
        "{:?}",
        inner.selection_range,
    );
}

#[test]
fn foreach_rename_reinstall_idiom_outline_has_no_garbled_dollar_symbol() {
    super::install_surfaces();
    // TP — `tk/library/accessibility.tcl`'s rename-and-reinstall idiom
    // must not show a `Function ${wtype}(args)` outline entry — the raw,
    // unresolved dynamic-name text — instead of the real per-element
    // wrapper names. Every symbol name in the outline must be real
    // Tcl identifier text; none may contain the literal `$` of an
    // unresolved substitution.
    let src = "proc button {args} {return orig_button}\n\
                   proc entry {args} {return orig_entry}\n\
                   namespace eval ::tk::accessible {\n    \
                   foreach wtype {button entry} {\n        \
                   rename ::$wtype ::tk::accessible::orig_$wtype\n        \
                   proc ::$wtype {args} {return wrapped}\n    \
                   }\n\
                   }\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let all = flat(&symbols);
    assert!(
        !all.iter().any(|(name, _)| name.contains('$')),
        "garbled dynamic-name symbol leaked into the outline: {all:?}"
    );
    assert!(find(&symbols, "button").is_some(), "{all:?}");
    assert!(find(&symbols, "entry").is_some(), "{all:?}");
}

#[test]
fn opt_proc_outline_shows_the_real_args_only_signature() {
    super::install_surfaces();
    // TP — without the analyser hook the stub's `{}`-arity `ProcDef`
    // stays in place and the outline shows an empty (or missing)
    // signature instead of the real `(args)` one.
    let src = "::tcl::OptProc greet {child -use -display} { return $child }\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let greet = find(&symbols, "greet").expect("greet symbol");
    assert_eq!(greet.detail.as_deref(), Some("(args)"), "{greet:?}");
}

const IRULES: &str = "f5-irules";

#[test]
fn irule_event_handlers_are_outline_symbols() {
    super::install_surfaces();
    // An iRule's structure is its `when` blocks; before the registry
    // `defines_symbol` on `when`, the outline listed only the variables
    // the handlers happened to set.
    let src = concat!(
        "when HTTP_REQUEST {\n",
        "    set host [HTTP::host]\n",
        "}\n",
        "when HTTP_RESPONSE priority 500 {\n",
        "    HTTP::header insert X-Served-By $host\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["HTTP_REQUEST", "HTTP_RESPONSE"]);
    assert!(
        symbols.iter().all(|s| s.kind == SymbolKind::Event),
        "{:?}",
        flat(&symbols)
    );
}

#[test]
fn irule_event_outline_ignores_unavailable_mutators() {
    super::install_surfaces();
    let src = concat!(
        "interp alias {} event {} when\n",
        "event HTTP_REQUEST {}\n",
        "rename when old_when\n",
        "::when CLIENT_DATA {}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    assert_eq!(
        symbols
            .iter()
            .filter(|symbol| symbol.kind == SymbolKind::Event)
            .map(|symbol| symbol.name.as_str())
            .collect::<Vec<_>>(),
        ["CLIENT_DATA"]
    );
}

#[test]
fn event_handler_range_spans_the_body_and_selects_the_event_name() {
    super::install_surfaces();
    let src = "when HTTP_REQUEST {\n    set host [HTTP::host]\n}\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    let handler = &symbols[0];
    // Selection is the event name on line 0; the range reaches the
    // closing brace so the outline can fold (and stick) the handler.
    assert_eq!(handler.selection_range.start_line, 0);
    assert_eq!(handler.selection_range.start_character, 5);
    assert_eq!(handler.range.end_line, 2);
    assert!(range_contains(handler.range, handler.selection_range));
}

#[test]
fn variables_set_in_a_handler_nest_under_it() {
    super::install_surfaces();
    // A `when` body is structural, not a scope, so its `set`s land in
    // the global scope alongside the handler.  They belong *under* it.
    let src = concat!(
        "set global_one 1\n",
        "when HTTP_REQUEST {\n",
        "    set inner 2\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["global_one", "HTTP_REQUEST"]);
    let handler = find(&symbols, "HTTP_REQUEST").expect("handler");
    assert_eq!(names(&handler.children), vec!["inner"]);
}

#[test]
fn invalid_nested_handler_is_not_an_outline_event() {
    super::install_surfaces();
    // `when` is strictly top-level in iRules. Its invalid nested spelling
    // must not manufacture a second event in the outline.
    let src = concat!(
        "when CLIENT_ACCEPTED {\n",
        "    when HTTP_REQUEST {\n",
        "        set deep 1\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["CLIENT_ACCEPTED"]);
    let outer = &symbols[0];
    assert!(
        outer.children.is_empty(),
        "the invalid nested handler body is inert data"
    );
    assert!(
        outer
            .children
            .iter()
            .all(|symbol| symbol.kind != SymbolKind::Event)
    );
}

#[test]
fn irules_outline_requires_braced_declaration_bodies() {
    super::install_surfaces();
    let symbols = document_symbols(
        "proc bare_proc {} return\n\
             proc quoted_proc {} \"return\"\n\
             proc malformed {} { return } extra\n\
             proc valid_proc {} { return }\n\
             when CLIENT_DATA bare_body\n\
             when SERVER_DATA \"quoted body\"\n\
             when HTTP_REQUEST {}",
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    let all = flat(&symbols);
    assert!(
        all.contains(&("valid_proc".to_owned(), SymbolKind::Function)),
        "{all:?}"
    );
    assert!(
        all.contains(&("HTTP_REQUEST".to_owned(), SymbolKind::Event)),
        "{all:?}"
    );
    for invalid in [
        "bare_proc",
        "quoted_proc",
        "malformed",
        "CLIENT_DATA",
        "SERVER_DATA",
    ] {
        assert!(
            !all.iter().any(|(name, _)| name == invalid),
            "non-braced or malformed declaration leaked into outline: {all:?}"
        );
    }
}

#[test]
fn plain_tcl_outline_is_unchanged_by_containment_nesting() {
    super::install_surfaces();
    // Every plain-Tcl body opens a scope, so nothing re-parents: the
    // nesting pass must leave these documents byte-identical.
    let src = concat!(
        "set top 1\n",
        "proc greet {name} {\n",
        "    set msg \"hi\"\n",
        "}\n",
        "namespace eval ns {\n",
        "    variable v 1\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["greet", "top", "ns"]);
    // `msg` is proc-local, so it is not an outline symbol at all — and
    // `greet` must not swallow `top` or `ns`, which sit outside it.
    assert_eq!(
        names(&find(&symbols, "greet").unwrap().children),
        [] as [&str; 0]
    );
    assert_eq!(names(&find(&symbols, "ns").unwrap().children), vec!["v"]);
}

#[test]
fn dynamic_event_name_is_not_an_outline_symbol() {
    super::install_surfaces();
    // `when $evt { … }` has no statically-known event; the definer walk
    // skips a non-constant name rather than listing `$evt`.
    let src = "set evt HTTP_REQUEST\nwhen $evt {\n    set x 1\n}\n";
    let all = flat(&document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    ));
    assert!(
        !all.iter().any(|(name, _)| name.contains('$')),
        "dynamic event name leaked into the outline: {all:?}"
    );
}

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

/// Definitions closing on the document's final line, in all four shapes:
/// LF and CRLF, each with and without a final newline.  The class fixture
/// keeps the reported module's structure — a top-level `oo::class
/// create` with a superclass, an instance variable, a constructor, and
/// methods — under invented names.
#[test]
fn symbol_ranges_stay_inside_the_document_when_definitions_end_at_eof() {
    super::install_surfaces();
    let sources: [(&str, &str); 3] = [
        (
            "class",
            concat!(
                "oo::class create Widget {\n",
                "    superclass WidgetBase\n",
                "    variable label\n",
                "    constructor {text} {\n",
                "        set label $text\n",
                "    }\n",
                "    method render {} {\n",
                "        puts \"widget $label\"\n",
                "    }\n",
                "}",
            ),
        ),
        ("proc", "proc demo {} {\n    set x 1\n    set y 2\n}"),
        (
            "namespace",
            "namespace eval ns {\n    proc a {} {\n        set x 1\n    }\n}",
        ),
    ];
    for (kind, base) in sources {
        for (eol, source) in [
            ("lf", base.to_owned()),
            ("crlf", base.replace('\n', "\r\n")),
        ] {
            assert_symbol_ranges_in_bounds(
                &source,
                &format!("{kind} at EOF, {eol}, no trailing newline"),
            );
            assert_symbol_ranges_in_bounds(
                &format!("{source}\n"),
                &format!("{kind} at EOF, {eol}, trailing newline"),
            );
        }
    }
}

// Namespace-resolved proc homing.

#[test]
fn tp_a_qualified_proc_written_outside_its_namespace_block_nests_under_it() {
    super::install_surfaces();
    // TP — the nico-robert/pix shape reduced: the
    // `namespace eval` blocks have already closed when the qualified
    // `proc` is written, yet tclsh puts it at `::pix::svg::parse` and
    // this LSP's own hover / definition / references all say so, so the
    // outline must not place it at top level.
    let src = concat!(
        "namespace eval ::pix {\n",
        "    namespace eval svg {\n",
        "    }\n",
        "}\n",
        "proc pix::svg::parse {a} {\n",
        "    return $a\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["::pix"], "{symbols:#?}");
    let svg = find(&symbols, "svg").expect("svg namespace node");
    assert_eq!(
        names(&svg.children),
        vec!["parse"],
        "the proc must nest under `pix > svg`: {symbols:#?}",
    );
}

#[test]
fn tn_a_proc_written_inside_its_namespace_block_still_nests_lexically() {
    super::install_surfaces();
    // TN — the ordinary case must be untouched: lexical and semantic
    // home agree, so nothing moves.
    let src = "namespace eval ::a {\n    proc caller {} {\n        return 1\n    }\n}\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let a = find(&symbols, "::a").expect("namespace node");
    assert_eq!(names(&a.children), vec!["caller"], "{symbols:#?}");
}

#[test]
fn tn_an_unqualified_top_level_proc_stays_at_top_level() {
    super::install_surfaces();
    // TN — a plain `proc greet` homes to `::`, which is the scope it was
    // written in, so it is not re-homed anywhere.
    let src = "proc greet {} { return 1 }\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["greet"], "{symbols:#?}");
}

#[test]
fn fp_a_qualified_proc_whose_namespace_is_never_opened_stays_where_written() {
    super::install_surfaces();
    // FP guard — re-homing must never invent a namespace node. With no
    // `namespace eval ::nowhere` in the document there is nothing to
    // nest under, so the symbol keeps its written position.
    let src = "proc nowhere::helper {} { return 1 }\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["helper"], "{symbols:#?}");
}

#[test]
fn fp_a_proc_nested_in_another_procs_body_is_never_re_homed() {
    super::install_surfaces();
    // FP guard — a `proc` written inside another proc's body belongs
    // under that proc in the outline, whatever its qualified name
    // spells: that is where the reader finds it.
    let src = concat!(
        "namespace eval ::ns {\n}\n",
        "proc outer {} {\n",
        "    proc ns::inner {} { return 1 }\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let outer = find(&symbols, "outer").expect("outer proc node");
    assert_eq!(names(&outer.children), vec!["inner"], "{symbols:#?}");
}

mod original_tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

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
        let source = "proc helper {argument} {return $argument}\nproc p\\uD800 {} {}\nwhen HTTP_REQUEST {}\n";
        let analysis = Analyser::new().analyse(source, "f5-irules");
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
            [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
        );
    }

    #[test]
    fn original_outline_preserves_opaque_declarations_and_canonical_moved_members_without_ui_maps()
    {
        super::super::install_surfaces();
        let source = "proc p\\uD800 {} {return A}\nproc p\\uD801 {} {return B}\noo::class create C\\uD800 {method m\\uD800 {} {return A}; renamemethod m\\uD800 moved}\noo::class create C\\uD801 {method m\\uD801 {} {return B}}\nset v\\uD800 1\nset v\\uD801 2\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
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
            [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
        );
    }

    #[test]
    // Implementation contract: naming.core.original-variable-outline-advice
    // docs/design/analysis/name-resolution-proofs/original-variable-outline-advice.md
    fn original_write_advice_cards_do_not_require_or_donate_storage_symbols() {
        super::super::install_surfaces();
        let source = "set v\\uD800 1\nset v\\uD801 2\nproc p {} {set local 3}\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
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
            [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
        );
    }

    #[test]
    // Implementation contract: naming.core.readonly-member-source-candidates
    // docs/design/analysis/name-resolution-proofs/readonly-member-source-candidates.md
    fn original_readonly_loop_names_are_outline_cards_without_static_declaration_keys() {
        super::super::install_surfaces();
        let source =
            "oo::class create C {foreach item {left right} {method $item {} {return body}}}";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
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
        let analysis = Analyser::new().analyse(source, "tcl9.0").clone();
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
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let symbols = super::document_symbols_from_analysis(source, &analysis);
        assert_eq!(symbols.len(), 2, "{symbols:?}");
        assert_ne!(symbols[0].name, symbols[1].name);
        for namespace in &symbols {
            assert_eq!(namespace.kind, SymbolKind::Namespace);
            assert_eq!(namespace.children.len(), 1);
            assert_eq!(namespace.children[0].name, "p");
        }
    }
}

mod registry_ledger_tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    #[test]
    fn original_registry_outline_uses_sealed_roles_and_names_after_reporting_maps_clear() {
        super::super::install_surfaces();
        // Implementation contract: naming.compiler.original-symbol-declaration-advice
        // docs/design/analysis/name-resolution-proofs/original-symbol-declaration-advice.md
        let source = r"package require tcltest; tcltest::test case\uD800 first -body {} -result {}; tcltest::test case\uD801 second -body {} -result {}";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let symbols = super::document_symbols_from_analysis(source, &analysis);
        assert_eq!(symbols.len(), 2);
        assert_ne!(symbols[0].name, symbols[1].name);
        assert!(symbols.iter().all(|symbol| symbol.kind == SymbolKind::Test));
        assert_eq!(
            super::document_symbols_from_analysis(&format!("# changed\n{source}"), &analysis),
            [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
        );
    }
}
