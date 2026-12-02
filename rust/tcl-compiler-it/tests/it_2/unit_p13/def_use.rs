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

//! Moved from `tcl-compiler/src/def_use.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::def_use::*;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;

#[test]
fn original_source_chains_refuse_same_symbols_from_another_source_image() {
    crate::install_surfaces();
    let source = "proc p {} {global g; set g 1}\np";
    let (_, first) = crate::unit_support::builders::logical_completion_unit(source, "tcl8.6");
    let (_, second) = crate::unit_support::builders::logical_completion_unit(source, "tcl8.6");
    let (symbol, identity) = first
        .top_level
        .ssa
        .source_variable_symbols()
        .next()
        .expect("authentic source MAY definition");
    assert_eq!(
        second.top_level.ssa.source_variable_symbol(symbol),
        Some(identity)
    );
    assert!(
        first
            .top_level
            .def_use
            .source_variable_symbol(&first.top_level.ssa, symbol)
            .is_some()
    );
    assert!(
        first
            .top_level
            .def_use
            .source_variable_symbol(&second.top_level.ssa, symbol)
            .is_none(),
        "same coordinate and typed source key cannot donate an old source graph"
    );
    assert!(
        first
            .top_level
            .def_use
            .cell_key(&first.top_level.ssa, symbol)
            .is_none()
    );
}

#[test]
fn return_reads_preserve_both_producers_across_alias_retargeting() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "proc p {} {set x OLD; set y NEW; upvar 0 x a; return \"$a[upvar 0 y a]$a\"}; p";
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.6",
    );
    let function = unit
        .procedures
        .get(&fixture_id(&unit.procedures, "::p"))
        .expect("authored fixture body");
    for name in ["x", "y"] {
        let symbol = function.ssa.var_symbol(name).expect("unambiguous producer");
        let cell = function.ssa.cell_key(symbol).expect("original location");
        assert!(
            function
                .def_use
                .chains
                .iter()
                .any(
                    |((key, _), chain)| function.def_use.cell_key(&function.ssa, *key)
                        == Some(cell)
                        && chain
                            .uses
                            .iter()
                            .any(|site| site.kind == UseKind::Terminator)
                ),
            "{name}: {:?}",
            function.def_use
        );
    }
}
