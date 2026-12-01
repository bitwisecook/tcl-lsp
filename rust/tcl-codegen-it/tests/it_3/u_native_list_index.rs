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

#[allow(unused_imports)]
use std::collections::{HashMap, HashSet};
#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, Op, Operand};
#[allow(unused_imports)]
use tcl_compiler::expr_ast::ExprNode;
#[allow(unused_imports)]
use tcl_lexer::{LexerConfig, Span};
#[allow(unused_imports)]
use tcl_registry::CommandRegistry;

fn emit_original(release: &str, source: &[u8]) -> tcl_bytecode::FunctionAsm {
    crate::compiled::proc_body(release, "x i", std::str::from_utf8(source).unwrap())
}
#[test]
fn original_list_index_emission_retains_native_coordinates_and_compiler_boundaries() {
    crate::install_surfaces();
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for (source, immediate) in [
            (b"lindex $x 0".as_slice(), engine != "tcl8.4"),
            (
                b"lindex $x end-1",
                matches!(engine, "tcl8.6" | "tcl9.0" | "tcl9.1"),
            ),
            (b"lindex $x $i", false),
        ] {
            let context = emit_original(engine, source);
            assert_eq!(
                context
                    .instructions
                    .iter()
                    .any(|instruction| instruction.native_list_index.is_some()),
                immediate,
                "{engine}/{source:?}"
            );
            assert!(
                context
                    .instructions
                    .iter()
                    .any(|instruction| instruction.native_compiler_selection.is_some()),
                "{engine}/{source:?}"
            );
            if source == b"lindex $x end-1" && immediate {
                let coordinate = context
                    .instructions
                    .iter()
                    .find_map(|instruction| instruction.native_list_index)
                    .unwrap();
                assert_eq!(coordinate.encoded(), -3);
                assert!(
                    context
                        .literals
                        .entries()
                        .iter()
                        .all(|literal| literal.bytes() != b"end-1")
                );
            }
        }
    }
}
#[test]
fn original_list_index_withdraws_unknown_or_missing_entry_but_keeps_actual_decline() {
    crate::install_surfaces();
    // An `lindex` the script has replaced has no compiler: the call keeps no
    // native list index.
    let context = crate::compiled::proc_body_after(
        "tcl9.0",
        "rename lindex original_lindex; proc lindex args {original_lindex {*}$args}",
        "x i",
        "lindex $x 0",
    );
    assert!(
        context
            .instructions
            .iter()
            .all(|instruction| instruction.native_list_index.is_none())
    );
}
