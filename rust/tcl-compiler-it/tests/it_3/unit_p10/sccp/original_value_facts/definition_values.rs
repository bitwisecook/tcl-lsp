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

//! The value one definition takes: constants, expressions, `incr` and variable references under the selected grammar.

use super::*;

#[test]
fn evaluate_def_assign_expr_retains_numeric_precision_and_conversion() {
    crate::install_surfaces();
    let unit = cu("set a 2; set x [expr {$a + 3}]");
    let facts = unit.top_level.semantic_values().unwrap();
    let analysis = facts
        .expression_iter()
        .find_map(|(_, analysis)| {
            (analysis.evaluation.value == TclValue::Int(5)).then_some(analysis)
        })
        .expect("the actual prepared expression computes 5");
    assert_ne!(
        analysis.evaluation.coercions,
        [] as [tcl_compiler::tcl_expr_eval::NativeCoercionObligation; 0]
    );
    assert!(
        !unit
            .top_level
            .sccp
            .values
            .values()
            .any(|value| { *value == LatticeValue::Const(ConstValue::int(5)) }),
        "a contents value alone cannot erase its retained-object conversion"
    );
}
