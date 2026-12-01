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
fn native_source_boundaries_keep_opaque_bytes_and_constructed_namespace() {
    crate::install_surfaces();
    // Non-UTF-8 parameter names and command source stay byte-exact.
    let registry = CommandRegistry::build_default();
    let source = tcl_lexer::SourceImage::native(b"set \xfe V".as_slice());
    let mut context = CodegenCtx::with_native_parameters(
        true,
        &[tcl_runtime_api::NameBytes::from(b"\xfe")],
        &registry,
    );
    context.set_source_image(source.clone());
    assert_eq!(context.lvt.entries()[0].as_bytes(), b"\xfe");
    context.set_command_source_span(Span::new(0, 7));
    let index = context.emit(Op::NOP, Vec::new());
    assert_eq!(context.instructions[index].source_cmd_text, source);
}

#[test]
fn source_lines_are_indexed_at_byte_boundaries() {
    crate::install_surfaces();
    // An instruction's line counts newlines up to its command's byte offset.
    let registry = CommandRegistry::build_default();
    for (offset, expected) in [(0, 1), (5, 1), (6, 2), (11, 2), (12, 3), (13, 4)] {
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.set_source("alpha\nβeta\n\ngamma");
        ctx.set_command_source_span(Span::empty(offset));
        let instruction = ctx.emit(Op::NOP, Vec::new());
        assert_eq!(
            ctx.instructions[instruction].source_line, expected,
            "{offset}"
        );
    }
}
