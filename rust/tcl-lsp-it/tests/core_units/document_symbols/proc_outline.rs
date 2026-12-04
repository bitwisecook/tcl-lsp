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
fn single_proc_emits_function_symbol() {
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    const DEPTH: usize = 300;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    crate::install_surfaces();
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
                [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn proc_symbol_range_contains_selection_range() {
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
    crate::install_surfaces();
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
