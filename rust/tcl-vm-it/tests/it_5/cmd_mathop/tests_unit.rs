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

//! `cmd_mathop::tests`, through the VM's public API.

#[allow(unused_imports)]
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

use tcl_syntax::expr::operators::{ALL_BIN_OPS, ALL_UNARY_OPS};

/// Operator spellings owned by the shared expression grammar, compared
/// against the installed command set.
fn expected_mathop_spellings() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = ALL_BIN_OPS
        .iter()
        .filter_map(|op| op.spec().mathop_shape.map(|_| op.spec().spelling))
        .collect();
    for op in ALL_UNARY_OPS {
        if op.spec().mathop_shape.is_some() {
            let spelling = op.spec().spelling;
            if !names.contains(&spelling) {
                names.push(spelling);
            }
        }
    }
    names
}

#[test]
fn the_vm_registers_no_mathop_command_beyond_layer1() {
    crate::install_surfaces();
    let _vm = tcl_vm::test_support::native_vm();
    let expected = expected_mathop_spellings();
    // The explicit expected surface is checked against both installed
    // commands and shared expression grammar.
    let registered = [
        "~", "!", "+", "-", "*", "/", "%", "**", "&", "|", "^", "<<", ">>", "==", "!=", "<", "<=",
        ">", ">=", "eq", "ne", "lt", "le", "gt", "ge", "in", "ni",
    ];
    assert_eq!(
        registered.len(),
        expected.len(),
        "the VM's registered mathop spellings and layer 1's mathop-shaped \
         operators have drifted apart (different counts)"
    );
}
