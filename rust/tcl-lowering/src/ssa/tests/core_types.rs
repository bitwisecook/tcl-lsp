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

// Data structure tests

#[test]
fn phi_construction() {
    let phi = Phi {
        name: Symbol(0),
        version: 3,
        incoming: HashMap::from([(BlockId(1), 1), (BlockId(2), 2)]),
    };
    assert_eq!(phi.name, Symbol(0));
    assert_eq!(phi.version, 3);
    assert_eq!(phi.incoming.len(), 2);
}

#[test]
fn ssa_statement_construction() {
    let stmt = SsaStatement {
        statement: Statement::AssignConst {
            span: Span::new(0, 10),
            name: "x".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        },
        uses: HashMap::new(),
        defs: HashMap::from([(Symbol(0), 1)]),
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    };
    assert_eq!(stmt.defs[&Symbol(0)], 1);
    assert_eq!(stmt.uses.len(), 0);
}

#[test]
fn ssa_block_construction() {
    let block = SsaBlock {
        name: "entry".into(),
        phis: vec![],
        statements: vec![],
        entry_versions: HashMap::new(),
        exit_versions: HashMap::from([(Symbol(0), 1)]),
    };
    assert_eq!(block.name, "entry");
    assert_eq!(block.phis, [] as [crate::ssa::Phi; 0]);
}

#[test]
fn array_relationships_use_physical_kinds_instead_of_key_text() {
    let mut elements = ArrayElems::default();
    elements.note(tcl_names::place::scalar(
        "literal(parenthesis)",
        "::",
        false,
    ));
    assert!(elements.elements.is_empty());
    let element = tcl_names::place::array_elem(
        "a",
        tcl_names::place::Index::literal("key"),
        "::N(parenthesis)",
        false,
    );
    let element_key = tcl_binding::var_resolve::canonical_binding_value_key(&element).unwrap();
    let mut root = element.clone();
    root.kind = tcl_names::place::PlaceKind::ArrayWhole;
    root.index = None;
    let root_key = tcl_binding::var_resolve::canonical_binding_value_key(&root).unwrap();
    elements.note(element);
    assert_eq!(elements.root_for_element(&element_key), Some(&root_key));
    assert_eq!(
        expand_defs(std::slice::from_ref(&element_key), &elements),
        vec![element_key, root_key]
    );
}

#[test]
fn ssa_function_construction() {
    let func = SsaFunction {
        name: "::test".into(),
        entry: BlockId(0),
        blocks: HashMap::new(),
        value_clobbers: HashMap::new(),
        idom: HashMap::new(),
        dominance_frontier: HashMap::new(),
        dominator_tree: HashMap::new(),
        block_names: vec!["entry".into()],
        var_names: Vec::new(),
        cell_names: Vec::new(),
        cell_keys: Vec::new(),
        cell_indices: Vec::new(),
        source_variables: FxHashMap::default(),
        source_may_effects: HashMap::new(),
        original_script_points: HashMap::new(),
        source_topology: HashMap::new(),
        var_to_symbol: rustc_hash::FxHashMap::default(),
        cell_to_symbol: rustc_hash::FxHashMap::default(),
        point_symbols: HashMap::new(),
        point_contexts: None,
        read_references: HashMap::new(),
        source_read_references: HashMap::new(),
        array_root_refresh_symbols: HashSet::new(),
        array_root_refresh_versions: HashSet::new(),
        unseen_call_versions: HashSet::new(),
        clobber_bindings: FxHashMap::default(),
    };
    assert_eq!(func.name, "::test");
}

#[test]
fn var_interner_assigns_first_seen_order_symbols() {
    let mut func = SsaFunction::trivial("::test", BlockId(0), vec!["entry".into()]);
    let x = func.intern_var("x");
    let y = func.intern_var("y");
    assert_eq!(x, Symbol(0));
    assert_eq!(y, Symbol(1));
    // Re-interning a known name returns the existing symbol.
    assert_eq!(func.intern_var("x"), x);
    assert_eq!(func.var_symbol("y"), Some(y));
    assert_eq!(func.var_symbol("missing"), None);
    assert_eq!(func.var_name(x), "x");
    assert_eq!(func.var_names(), ["x".to_string(), "y".to_string()]);
}
