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
    crate::compiled::entry_body(release, "pattern", std::str::from_utf8(source).unwrap())
}

#[test]
fn original_info_commands_compiler_keeps_conditional_list_geometry() {
    crate::install_surfaces();
    // naming.compiler.original-info-commands-literal-resolution
    // docs/design/analysis/name-resolution-proofs/compiler-original-info-commands-literal-resolution.md
    // Software instruction-consumer control; native measurements are recorded
    // independently in the proof with this question identifier.
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(engine).unwrap();
        for source in [
            b"info commands ::set".as_slice(),
            b"info commands ::missing",
        ] {
            let context = emit(engine, source);
            let operations: Vec<_> = context.instructions.iter().map(|item| item.op).collect();
            if profile.vm_runtime_version < tcl_dialect::TclVersion::V8_6 {
                assert!(!operations.contains(&Op::RESOLVE_CMD), "{engine}");
                assert!(
                    operations
                        .iter()
                        .any(|op| matches!(op, Op::INVOKE_STK1 | Op::INVOKE_STK4))
                );
                continue;
            }
            let resolve = operations
                .iter()
                .position(|op| *op == Op::RESOLVE_CMD)
                .unwrap();
            assert_eq!(operations[resolve + 1], Op::DUP, "{engine}");
            assert_eq!(operations[resolve + 2], Op::STR_LEN, "{engine}");
            assert!(matches!(
                operations[resolve + 3],
                Op::JUMP_FALSE1 | Op::JUMP_FALSE4
            ));
            assert_eq!(operations[resolve + 4], Op::LIST, "{engine}");
            assert_eq!(
                context.instructions[resolve + 4].operands,
                vec![Operand::Imm(1)]
            );
        }
    }
}

#[test]
fn original_info_commands_compiler_requires_literal_pattern_and_actual_worker() {
    crate::install_surfaces();
    // naming.compiler.original-info-commands-literal-resolution
    // docs/design/analysis/name-resolution-proofs/compiler-original-info-commands-literal-resolution.md
    // This tests producer refusal, not runtime command absence or Tcl semantics.
    for source in [b"info commands $pattern".as_slice(), b"info commands ::s*"] {
        let context = emit("tcl9.1", source);
        assert!(
            !context
                .instructions
                .iter()
                .any(|item| item.op == Op::RESOLVE_CMD)
        );
    }
    // A worker the script has replaced has no compiler.
    let context = crate::compiled::proc_body_after(
        "tcl9.1",
        "rename ::tcl::info::commands ::saved_info_commands; proc ::tcl::info::commands args {::saved_info_commands {*}$args}",
        "pattern",
        "info commands ::set",
    );
    assert!(
        !context
            .instructions
            .iter()
            .any(|item| item.op == Op::RESOLVE_CMD)
    );
}

#[test]
fn original_namespace_which_compiler_requires_the_selected_worker_hook() {
    crate::install_surfaces();
    // A worker the script has replaced has no compiler.
    let context = crate::compiled::proc_body_after(
        "tcl9.1",
        "rename ::tcl::namespace::which ::saved_namespace_which; proc ::tcl::namespace::which args {::saved_namespace_which {*}$args}",
        "pattern",
        "namespace which -command ::set",
    );
    assert!(
        !context
            .instructions
            .iter()
            .any(|item| item.op == Op::RESOLVE_CMD)
    );
}
