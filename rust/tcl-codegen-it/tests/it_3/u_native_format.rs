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

#[test]
fn original_format_instruction_keeps_single_value_and_mixed_piece_order() {
    crate::install_surfaces();
    for name in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for (source, concatenates) in [
            (b"format {%s} $a".as_slice(), false),
            (b"format {A%s%%B%s} $a $b".as_slice(), true),
        ] {
            let context =
                crate::compiled::proc_body(name, "a b", std::str::from_utf8(source).unwrap());
            let counts = context
                .instructions
                .iter()
                .filter(|instruction| instruction.op == Op::STR_CONCAT1)
                .map(|instruction| instruction.operands.clone())
                .collect::<Vec<_>>();
            assert_eq!(
                counts,
                if concatenates {
                    vec![vec![Operand::Imm(4)]]
                } else {
                    vec![]
                },
                "{name}: {source:?}"
            );
            if concatenates {
                let fragments = context
                    .literals
                    .entries()
                    .iter()
                    .filter(|literal| literal.bytes() == b"A" || literal.bytes() == b"%B")
                    .map(tcl_bytecode::NativeStringLiteral::bytes)
                    .collect::<Vec<_>>();
                assert_eq!(fragments, vec![b"A".as_slice(), b"%B".as_slice()]);
            }
        }
    }
}

#[test]
fn original_c90_hex_decline_keeps_ordinary_invocation_emission() {
    crate::install_surfaces();
    let context = crate::compiled::proc_body("tcl9.0", "x", "format %x $x");
    let invokes = context
        .instructions
        .iter()
        .filter(|instruction| instruction.op == Op::INVOKE_STK1)
        .map(|instruction| instruction.operands.clone())
        .collect::<Vec<_>>();
    assert_eq!(invokes, vec![vec![Operand::Imm(3)]]);
    assert!(
        !context
            .instructions
            .iter()
            .any(|instruction| instruction.op == Op::STR_CONCAT1)
    );
}
