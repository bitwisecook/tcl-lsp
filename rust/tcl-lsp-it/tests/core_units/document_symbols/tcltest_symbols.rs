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

#[test]
fn tp_legacy_positional_test_name_is_a_symbol() {
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
    assert_eq!(
        document_symbols(
            "",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
        ),
        [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
    );
}
