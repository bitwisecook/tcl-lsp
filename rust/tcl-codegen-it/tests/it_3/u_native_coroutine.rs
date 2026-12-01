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
fn original_coroutine_emission_keeps_native_head_namespace_and_operand_order() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for (source, terminal) in [
            (
                b"tailcall target [set seen VALUE]".as_slice(),
                if dialect == "tcl9.1" {
                    Op::TAILCALL4
                } else {
                    Op::TAILCALL
                },
            ),
            (b"yield [set seen VALUE]", Op::YIELD),
            (b"yieldto target [set seen VALUE]", Op::YIELD_TO_INVOKE),
        ] {
            let context =
                crate::compiled::proc_body(dialect, "", std::str::from_utf8(source).unwrap());
            let ops = context
                .instructions
                .iter()
                // Portable source boundaries may carry metadata-only NOPs.
                // Compare the operations which prepare/evaluate native operands.
                .map(|instruction| instruction.op)
                .filter(|op| *op != Op::NOP)
                .collect::<Vec<_>>();
            assert!(ops.contains(&terminal), "{dialect}: {ops:?}");
            if terminal == Op::TAILCALL {
                assert!(
                    !ops.contains(&Op::CURRENT_NAMESPACE),
                    "{dialect}: no namespace object before native execution"
                );
                assert!(
                    context
                        .literals
                        .entries()
                        .iter()
                        .any(|literal| literal == "tailcall")
                );
            } else if terminal == Op::TAILCALL4 || terminal == Op::YIELD_TO_INVOKE {
                let namespace = ops.iter().position(|op| *op == Op::CURRENT_NAMESPACE);
                let call = ops.iter().position(|op| *op == terminal);
                assert!(
                    namespace < call && namespace.is_some(),
                    "{dialect}: {ops:?}"
                );
            }
        }
    }
}
