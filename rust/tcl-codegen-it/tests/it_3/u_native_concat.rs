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
fn original_concat_changed_worker_keeps_generic_dispatch_and_unknown_withdrawal() {
    crate::install_surfaces();
    // A `concat` the script has replaced has no compiler: the call is a
    // generic invoke with no compiler selection.
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let context = crate::compiled::proc_body_after(
            name,
            "rename concat original_concat; proc concat args {original_concat {*}$args}",
            "a b c",
            "concat $a $b",
        );
        assert!(
            !context
                .instructions
                .iter()
                .any(|instruction| instruction.op == Op::CONCAT_STK
                    || instruction.native_compiler_selection.is_some()),
            "{name}"
        );
        assert!(
            context
                .instructions
                .iter()
                .any(|instruction| matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4)),
            "{name}"
        );
    }
}
