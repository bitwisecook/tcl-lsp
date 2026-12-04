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

//! Moved from `tcl-compiler/src/loops.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::interprocedural::test_body_identity::{fixture_id, fixture_id_if_present};
use tcl_lowering::loops::*;
use tcl_registry::model::ingress::static_context_for;

// The loop snippets below are real Tcl loops verified against tclsh8.6/9.0
// (iteration counts: for→3, while→3, foreach→3, continue→4, nested 2×2→4);
// the natural-loop forest is the compiler's CFG-derived view of them.
fn forest_for(src: &str, qname: &str) -> LoopForest {
    let registry = static_context_for("tcl8.6").commands();
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let fu = if qname == "::top" {
        &cu.top_level
    } else {
        cu.procedures
            .get(&fixture_id(&cu.ir_module.procedures, qname))
            .expect("proc must exist")
    };
    build_loop_forest(&fu.cfg, &fu.ssa, &fu.sccp.executable_blocks)
}

#[test]
fn continue_adds_a_back_edge_without_extra_header() {
    crate::install_surfaces();
    // `continue` jumps to the loop's continuation, so the header gains a
    // second back edge (latch) but stays a single natural loop.
    let f = forest_for(
        "proc f {} { for {set i 0} {$i<5} {incr i} { if {$i==2} continue; puts $i } }",
        "::f",
    );
    assert_eq!(f.loops.len(), 1, "continue does not create a new loop");
    // headers() reflects the single header.
    assert_eq!(f.headers().len(), 1);
}

#[test]
fn dominates_walks_the_idom_chain() {
    crate::install_surfaces();
    // Build a real function and assert the entry dominates every block,
    // and a block does not dominate the entry.
    let registry = static_context_for("tcl8.6").commands();
    let cu = CompilationUnit::build_for(
        "proc f {} { for {set i 0} {$i < 3} {incr i} { puts $i } }",
        registry.facts(),
        false,
    );
    let fu = fixture_id_if_present(&cu.procedures, "::f")
        .and_then(|id| cu.procedures.get(&id))
        .unwrap();
    let entry = fu.ssa.entry;
    // Entry dominates itself (base case).
    assert!(dominates(&fu.ssa, entry, entry));
    // Entry dominates every reachable block.
    for &b in &fu.sccp.executable_blocks {
        assert!(
            dominates(&fu.ssa, entry, b),
            "entry must dominate every executable block"
        );
    }
}

#[test]
fn for_loop_yields_one_natural_loop() {
    crate::install_surfaces();
    let f = forest_for(
        "proc f {} { for {set i 0} {$i < 3} {incr i} { puts $i } }",
        "::f",
    );
    assert_eq!(f.loops.len(), 1, "a single for-loop is one natural loop");
    let l = &f.loops[0];
    // Header, ≥1 latch, and the header is part of the loop body set.
    assert_ne!(l.header, "");
    assert!(!l.latches.is_empty(), "back edge implies a latch");
    assert!(l.blocks.contains(&l.header), "header is in its own loop");
    // blocks/latches are sorted (the deterministic contract).
    let mut sorted = l.blocks.clone();
    sorted.sort();
    assert_eq!(l.blocks, sorted, "blocks must be sorted");
}

#[test]
fn foreach_loop_is_a_natural_loop() {
    crate::install_surfaces();
    let f = forest_for("proc f {} { foreach x {a b c} { puts $x } }", "::f");
    assert_eq!(f.loops.len(), 1);
}

#[test]
fn forest_is_deterministic() {
    crate::install_surfaces();
    // Same source twice → identical forest (sorted blocks/latches, RPO order).
    let src =
        "proc f {} { for {set i 0} {$i<2} {incr i} { for {set j 0} {$j<2} {incr j} { puts $i } } }";
    assert_eq!(forest_for(src, "::f").loops, forest_for(src, "::f").loops);
}

#[test]
fn nested_loops_yield_two_headers() {
    crate::install_surfaces();
    let f = forest_for(
        "proc f {} { for {set i 0} {$i<2} {incr i} { for {set j 0} {$j<2} {incr j} { puts $i } } }",
        "::f",
    );
    assert_eq!(f.loops.len(), 2, "nested for-loops are two natural loops");
    // Distinct headers.
    let headers = f.headers();
    assert_ne!(headers[0], headers[1]);
}

#[test]
fn straight_line_code_has_no_loops() {
    crate::install_surfaces();
    let f = forest_for("proc f {} { set i 1; return $i }", "::f");
    assert_eq!(f.loops.len(), 0, "no back edge → empty forest");
    assert_eq!(f.headers(), [] as [&str; 0]);
}

#[test]
fn while_loop_is_a_natural_loop() {
    crate::install_surfaces();
    let f = forest_for("proc f {} { set i 0; while {$i < 3} { incr i } }", "::f");
    assert_eq!(f.loops.len(), 1);
}
