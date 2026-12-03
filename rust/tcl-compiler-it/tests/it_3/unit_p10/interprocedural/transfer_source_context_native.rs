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

//! Moved from `tcl-compiler/src/interprocedural/transfer/source_context/native.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_values::lattice::ConstValue;
use tcl_values::lattice::LatticeValue;
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_registry::value_transfer::NumericValue;
// p10-parent-use

#[test]
fn native_variable_unknown_or_stateful_children_do_not_supply_values() {
    crate::install_surfaces();
    let current = tcl_registry::model::ingress::static_context_for("tcl8.6");
    for text in [
        "proc p {} {set known [missing-command abcde]; return $known}\n",
        "proc p {value} {set known [string length $value]; return $known}\n",
        "proc p {} {set known [set other VALUE]; return $known}\n",
        "proc p {} {set known [error FAILED]; return $known}\n",
    ] {
        let unit =
            CompilationUnit::build_for_dialect(text, current.commands().facts(), false, "tcl8.6");
        let body = *unit
            .ir_module
            .facts
            .original_native_declaration_body_units
            .keys()
            .next()
            .unwrap();
        let function = unit.function_for_body(Some(body)).unwrap();
        let symbol = function.ssa.var_symbol("known").unwrap();
        assert!(!matches!(
            function.sccp.values.get(&(symbol, 1)),
            Some(LatticeValue::Const(_))
        ));
    }
}

/// Rewritten (item 264a): the native body's `set known [string length
/// abcde]` settles 5. The private `NativeSummaryContext` store/value
/// operation checks (foreign tokens, defs, SSA) are dropped.
#[test]
fn native_normal_store_joins_one_actual_ssa_receiver() {
    crate::install_surfaces();
    let current = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = current.commands();
    let text = "proc p {} {set known [string length abcde]; return $known}\n";
    let unit = CompilationUnit::build_for_dialect(text, registry.facts(), false, "tcl8.6");
    let (body, _) = unit
        .ir_module
        .facts
        .original_native_declaration_body_units
        .iter()
        .next()
        .unwrap();
    let function = unit.function_for_body(Some(*body)).unwrap();
    let symbol = function.ssa.var_symbol("known").unwrap();
    assert!(matches!(
        function.sccp.values.get(&(symbol, 1)),
        Some(LatticeValue::Const(ConstValue::Number(NumericValue::Int(
            5
        ))))
    ));
}
