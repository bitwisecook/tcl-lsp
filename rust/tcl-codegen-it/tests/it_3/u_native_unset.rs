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

fn emit(release: &str, source: &[u8]) -> tcl_bytecode::FunctionAsm {
    crate::compiled::proc_body(
        release,
        "name other names",
        std::str::from_utf8(source).unwrap(),
    )
}

#[test]
fn original_unset_emits_native_receivers_and_sequential_callback_operands() {
    crate::install_surfaces();
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let modern = matches!(name, "tcl8.6" | "tcl9.0" | "tcl9.1");
        for (source, opcodes) in [
            (
                b"unset x a(k) ::g".as_slice(),
                vec![Op::UNSET_SCALAR, Op::UNSET_ARRAY, Op::UNSET_STK],
            ),
            (b"unset -- $name $other", vec![Op::UNSET_STK, Op::UNSET_STK]),
            (
                b"unset a([set ::seen FIRST]) b([set ::seen SECOND])",
                vec![Op::UNSET_ARRAY, Op::UNSET_ARRAY],
            ),
        ] {
            let ctx = emit(name, source);
            let actual: Vec<_> = ctx
                .instructions
                .iter()
                .filter_map(|instruction| {
                    matches!(
                        instruction.op,
                        Op::UNSET_SCALAR | Op::UNSET_ARRAY | Op::UNSET_STK | Op::UNSET_ARRAY_STK
                    )
                    .then_some(instruction.op)
                })
                .collect();
            assert_eq!(
                actual,
                if modern { opcodes } else { Vec::new() },
                "{name}: {source:?}"
            );
            if modern {
                assert!(
                    ctx.instructions
                        .iter()
                        .any(|instruction| instruction.native_compiler_selection.is_some())
                );
            }
        }
        let declined = emit(name, b"unset x $name");
        assert!(
            !declined
                .instructions
                .iter()
                .any(|instruction| matches!(instruction.op, Op::UNSET_STK | Op::UNSET_SCALAR))
        );
    }
}

#[test]
fn original_unset_changed_worker_keeps_generic_and_unknown_hook_withdrawal() {
    crate::install_surfaces();
    // An `unset` the script has replaced has no compiler: the call stays
    // generic.
    let ctx = crate::compiled::proc_body_after(
        "tcl9.0",
        "rename unset original_unset; proc unset args {original_unset {*}$args}",
        "name other names",
        "unset x",
    );
    assert!(
        !ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::UNSET_SCALAR)
    );
}
