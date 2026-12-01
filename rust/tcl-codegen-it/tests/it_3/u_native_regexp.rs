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
    crate::compiled::entry_body(release, "re s", std::str::from_utf8(source).unwrap())
}

// Expectations are the tclsh 9.0.4 `disassemble lambda {re s} ...` listings:
// the pattern push or load, `loadScalar1 %v1`, then the matcher.
// tclsh 9.0.4 pushes "regexp" and invokes the command for these shapes.
#[test]
fn c9_regexp_declined_shapes_invoke_the_command() {
    crate::install_surfaces();

    for source in [
        b"regexp -abc $s".as_slice(),
        b"regexp -all abc $s",
        b"regexp abc $s re",
    ] {
        let name = String::from_utf8_lossy(source);
        let context = emit("tcl9.0", source);
        assert!(
            context
                .instructions
                .iter()
                .any(|item| matches!(item.op, Op::INVOKE_STK1 | Op::INVOKE_STK4)),
            "{name}"
        );
        assert!(
            !context
                .instructions
                .iter()
                .any(|item| matches!(item.op, Op::REGEXP | Op::STR_MATCH | Op::STR_EQ)),
            "{name}"
        );
    }
}
