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

//! Moved from `tcl-compiler/src/dataflow_graph.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::BTreeSet;
use std::collections::HashMap as Map;
use tcl_compiler::command_binding::cfg::Function as CfgFunction;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::dataflow_graph::*;
use tcl_compiler::def_use::build_def_use_chains;
use tcl_compiler::sccp::sccp;
use tcl_compiler::ssa::SsaFunction;
use tcl_compiler::ssa::{SsaBlock, SsaStatement};
use tcl_lexer::Span;
use tcl_values::expr::FoldPolicy;

fn assign_const_ssa(ssa: &mut SsaFunction, name: &str, value: &str, ver: u32) -> SsaStatement {
    // `SsaStatement.defs` is keyed by interned `Symbol`; intern the name
    // against the function so the def-use chain resolves it back by name.
    let sym = ssa.intern_var(name);
    let mut defs = Map::new();
    defs.insert(sym, ver);
    SsaStatement {
        statement: Statement::AssignConst {
            span: Span::new(0, 0),
            name: name.into(),
            value: value.into(),
            name_braced: false,
            value_span: None,
        },
        uses: Map::new(),
        defs,
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    }
}

fn empty_ssa_block(name: &str) -> SsaBlock {
    SsaBlock {
        name: name.into(),
        phis: Vec::new(),
        statements: Vec::new(),
        entry_versions: Map::new(),
        exit_versions: Map::new(),
    }
}

#[test]
fn extract_node_per_def_with_sccp_lattice() {
    crate::install_surfaces();
    let mut cfg = CfgFunction::new("::top", "entry");
    let entry_id = cfg.entry;
    cfg.blocks.get_mut(&entry_id).unwrap().terminator =
        Some(tcl_compiler::command_binding::cfg::Terminator::Return {
            expr_base: None,
            tokens: None,
            value: None,
            value_word: None,
            span: None,
            expr: None,
            braced: false,
        });

    let mut ssa = SsaFunction::trivial("::top", cfg.entry, cfg.block_names().to_vec());
    let mut entry = empty_ssa_block("entry");
    let s = assign_const_ssa(&mut ssa, "x", "42", 1);
    entry.statements.push(s);
    ssa.blocks.insert(entry_id, entry);

    let du = build_def_use_chains(&ssa, Some(&cfg), tcl_lexer::LexerConfig::default());
    let registry = tcl_registry::CommandRegistry::build_default();
    let sccp_result = sccp(
        &cfg,
        &ssa,
        None,
        FoldPolicy::default(),
        tcl_compiler::sccp::TraceInputs {
            source_metadata_input: None,
            registry: registry.facts(),
            traced_variables: &BTreeSet::new(),
            has_dynamic_variable_trace: false,
            deferred_writes: &tcl_compiler::command_binding::ir::NO_DEFERRED_WRITES,
            analysis_context: None,
            existence: None,
        },
    );
    let g = extract_function_dataflow::<std::collections::hash_map::RandomState>(
        "::top",
        &ssa,
        &du,
        Some(&sccp_result),
        None,
        None,
    );

    assert_eq!(g.function_name, "::top");
    assert_eq!(g.total_defs, 1);
    let node = g
        .nodes
        .iter()
        .find(|n| n.name == "x")
        .expect("x node present");
    assert_eq!(node.version, 1);
    assert_eq!(node.def_kind, "statement");
    assert_eq!(node.lattice, "CONST(42)");
    assert!(node.is_dead);
}

#[test]
fn source_only_nodes_keep_function_symbols_and_require_the_original_graph() {
    crate::install_surfaces();
    let source = "proc p {} {global g; set g 1}\np";
    let (_, unit) = crate::unit_support::builders::logical_completion_unit(source, "tcl8.6");
    let (_, foreign) = crate::unit_support::builders::logical_completion_unit(source, "tcl8.6");
    let function = &unit.top_level;
    let symbols: std::collections::HashSet<_> = function
        .ssa
        .source_variable_symbols()
        .map(|(symbol, _)| symbol)
        .collect();
    assert!(
        !symbols.is_empty(),
        "the real source effect producer must run"
    );
    let graph = extract_function_dataflow::<std::collections::hash_map::RandomState>(
        &function.name,
        &function.ssa,
        &function.def_use,
        None,
        None,
        None,
    );
    for symbol in &symbols {
        let nodes: Vec<_> = graph
            .nodes
            .iter()
            .filter(|node| node.symbol == Some(*symbol))
            .collect();
        assert!(
            !nodes.is_empty(),
            "a genuine source definition remains visible"
        );
        assert!(nodes.iter().all(|node| node.cell.is_empty()));
    }
    let stale = extract_function_dataflow::<std::collections::hash_map::RandomState>(
        &function.name,
        &function.ssa,
        &foreign.top_level.def_use,
        None,
        None,
        None,
    );
    assert!(
        stale
            .nodes
            .iter()
            .all(|node| node.symbol.is_none_or(|symbol| !symbols.contains(&symbol)))
    );
}
