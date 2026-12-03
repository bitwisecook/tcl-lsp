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

//! Moved from `tcl-compiler/src/intervals.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::interprocedural::test_body_identity::fixture_id_if_present;
use tcl_compiler::intervals::*;

#[test]
fn compute_intervals_end_to_end() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::model::ingress::static_context_for;
    crate::install_surfaces();
    let registry = static_context_for("tcl8.6").commands();
    // A constant assignment gives a point interval the analysis can infer.
    let cu = CompilationUnit::build_for(
        "proc f {} { set x 5\n incr x\n return $x }",
        registry.facts(),
        false,
    );
    let fu = fixture_id_if_present(&cu.procedures, "::f")
        .and_then(|id| cu.procedures.get(&id))
        .expect("proc");
    let intervals = compute_intervals_with(
        &fu.cfg,
        &fu.ssa,
        &fu.sccp.values,
        numbers_for_dialect(Some(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )),
    );
    // The analysis runs and produces a (possibly empty but well-formed) map;
    // every computed interval is a valid lattice element (not the lo>hi
    // sentinel unless explicitly bottom).
    for &i in intervals.values() {
        assert!(
            !i.is_bottom() || i == BOTTOM,
            "computed interval must be a sound lattice element: {i:?}"
        );
    }
}

/// The increment's interval is the registry's `IntegerAdd` over the
/// cell and the amount, and a `$var` amount contributes the interval
/// it holds.
#[test]
fn incr_adds_the_interval_of_a_var_amount() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::model::ingress::static_context_for;
    crate::install_surfaces();
    let registry = static_context_for("tcl8.6").commands();
    let cu = CompilationUnit::build_for(
        "proc f {} { set n 3\n set x 5\n incr x $n\n return $x }",
        registry.facts(),
        false,
    );
    let fu = fixture_id_if_present(&cu.procedures, "::f")
        .and_then(|id| cu.procedures.get(&id))
        .expect("proc");
    let intervals = compute_intervals_with(
        &fu.cfg,
        &fu.ssa,
        &fu.sccp.values,
        numbers_for_dialect(Some(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )),
    );
    let x = fu.ssa.var_symbol("x").expect("x");
    let last = intervals
        .iter()
        .filter(|((sym, _), _)| *sym == x)
        .max_by_key(|((_, ver), _)| *ver)
        .map(|(_, interval)| *interval)
        .expect("x has an interval");
    assert_eq!(last, constant(8));
}
