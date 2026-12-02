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

//! The SSA data structures: φ nodes, statements, blocks, functions, array-root refresh symbols and the interner.

use super::*;

#[test]
fn array_refresh_preserves_parentheses_in_its_namespace_identity() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        "namespace eval {::N(parenthesis)} {proc p {} {variable a; set a(key) OLD; set a(key) NEW; return $a(key)}}",
        registry.facts(),
        false,
    );
    let function = unit.function("::N(parenthesis)::p").unwrap();
    let root = function
        .ssa
        .cell_symbol("::N(parenthesis)::a")
        .expect("qualified physical root");
    assert!(function.ssa.is_array_root_refresh_symbol(root));
    assert_eq!(function.ssa.cell_symbol("::N"), None);
}

#[test]
fn scalar_recreation_does_not_inherit_array_refresh_classification() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "proc f {} {set a(key) OLD; unset a; set a 5; return $a}";
    let unit =
        tcl_compiler::compilation_unit::CompilationUnit::build_for(source, registry.facts(), false);
    let function = unit.function("::f").unwrap();
    let mut refreshes = HashSet::new();
    let mut scalar_stores = HashSet::new();
    for statement in function
        .ssa
        .blocks
        .values()
        .flat_map(|block| &block.statements)
    {
        for (&symbol, &version) in &statement.defs {
            if function.ssa.is_array_root_refresh_version(symbol, version) {
                assert!(!function.ssa.is_array_root_refresh_symbol(symbol));
                if source
                    .get(statement.statement.span().start() as usize..)
                    .is_some_and(|written| written.starts_with("set a(key) OLD"))
                {
                    refreshes.insert(statement.statement.span().start());
                }
            }
            if source
                .get(statement.statement.span().start() as usize..)
                .is_some_and(|written| written.starts_with("set a 5"))
            {
                scalar_stores.insert(statement.statement.span().start());
                assert!(!function.ssa.is_array_root_refresh_version(symbol, version));
            }
        }
    }
    // The element store refreshes its aggregate root, and recreation
    // writes a scalar. Destruction may carry a separate invalidation.
    assert_eq!(refreshes.len(), 1);
    assert_eq!(scalar_stores.len(), 1);
}

#[test]
fn synthetic_array_root_refresh_is_not_dictionary_value_contents() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "jim"] {
        let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            "proc f {} {set a(key) OLD; set a(key) NEW; return $a(key)}",
            registry.facts(),
            false,
        );
        let function = unit.function("::f").unwrap();
        let refreshes: Vec<_> = function
            .ssa
            .cell_names()
            .iter()
            .enumerate()
            .filter_map(|(index, name)| {
                let symbol = Symbol(u32::try_from(index).unwrap());
                function
                    .ssa
                    .is_array_root_refresh_symbol(symbol)
                    .then_some(name)
            })
            .collect();
        if profile == "tcl8.6" {
            assert_eq!(refreshes.len(), 1, "{refreshes:?}");
        } else {
            assert!(refreshes.is_empty(), "{refreshes:?}");
        }
    }
}
