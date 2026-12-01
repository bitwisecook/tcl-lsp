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

fn emit(release: &str) -> tcl_bytecode::FunctionAsm {
    emit_source(release, b"namespace tail $value")
}

fn emit_source(release: &str, source: &[u8]) -> tcl_bytecode::FunctionAsm {
    crate::compiled::proc_body(release, "value", std::str::from_utf8(source).unwrap())
}

#[test]
fn original_namespace_tail_emits_the_observed_counted_compiler_program() {
    crate::install_surfaces();
    // naming.namespace.original-counted-tail-compiler-and-runtime
    // docs/design/analysis/name-resolution-proofs/original-counted-tail-compiler-and-runtime.md
    // Proof: naming.namespace.original-counted-tail-compiler-and-runtime. The three
    // C8.6+ disassemblies share this program; C8.4/8.5 invoke the worker.
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(engine).unwrap();
        let context = emit(engine);
        let operations: Vec<_> = context.instructions.iter().map(|item| item.op).collect();
        if profile.vm_runtime_version < tcl_dialect::TclVersion::V8_6 {
            assert!(!operations.contains(&Op::STR_RFIND), "{engine}");
            assert!(!operations.contains(&Op::STR_RANGE), "{engine}");
            assert!(
                operations
                    .iter()
                    .any(|op| matches!(op, Op::INVOKE_STK1 | Op::INVOKE_STK4))
            );
            continue;
        }
        let search = operations
            .iter()
            .position(|op| *op == Op::STR_RFIND)
            .unwrap();
        assert_eq!(operations[search - 1], Op::OVER, "{engine}");
        assert_eq!(operations[search + 1], Op::DUP, "{engine}");
        assert_eq!(operations[search + 3], Op::GE, "{engine}");
        assert!(matches!(
            operations[search + 4],
            Op::JUMP_FALSE1 | Op::JUMP_FALSE4
        ));
        assert_eq!(operations[search + 6], Op::ADD, "{engine}");
        assert_eq!(operations[search + 8], Op::STR_RANGE, "{engine}");
        assert_eq!(
            context.instructions[search].native_switch_version,
            Some(profile.vm_runtime_version),
            "{engine}"
        );
    }
}

#[test]
fn original_namespace_tail_unknown_worker_withdraws_the_compiler_program() {
    crate::install_surfaces();
    // naming.namespace.original-counted-tail-compiler-and-runtime
    // docs/design/analysis/name-resolution-proofs/original-counted-tail-compiler-and-runtime.md
    // A worker the script has replaced has no compiler.
    let context = crate::compiled::proc_body_after(
        "tcl9.1",
        "rename ::tcl::namespace::tail ::saved_namespace_tail; proc ::tcl::namespace::tail args {::saved_namespace_tail {*}$args}",
        "value",
        "namespace tail $value",
    );
    assert!(
        !context
            .instructions
            .iter()
            .any(|item| matches!(item.op, Op::STR_RFIND | Op::STR_RANGE))
    );
}

#[test]
fn original_namespace_qualifiers_emits_the_observed_counted_compiler_loop() {
    crate::install_surfaces();
    // naming.namespace.original-counted-qualifiers-compiler-and-runtime
    // docs/design/analysis/name-resolution-proofs/original-counted-qualifiers-compiler-and-runtime.md
    // Proof: naming.namespace.original-counted-qualifiers-compiler-and-runtime.
    // The C8.6+ disassemblies retain the back edge that strips a colon run.
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(engine).unwrap();
        let context = emit_source(engine, b"namespace qualifiers $value");
        let operations: Vec<_> = context.instructions.iter().map(|item| item.op).collect();
        let version = profile.vm_runtime_version;
        if version < tcl_dialect::TclVersion::V8_6 {
            assert!(!operations.contains(&Op::STR_RFIND), "{engine}");
            assert!(!operations.contains(&Op::STR_INDEX), "{engine}");
            assert!(
                operations
                    .iter()
                    .any(|op| matches!(op, Op::INVOKE_STK1 | Op::INVOKE_STK4))
            );
            continue;
        }
        let search = operations
            .iter()
            .position(|op| *op == Op::STR_RFIND)
            .unwrap();
        assert_eq!(operations[search - 1], Op::OVER, "{engine}");
        assert_eq!(operations[search + 2], Op::SUB, "{engine}");
        assert_eq!(operations[search + 3], Op::OVER, "{engine}");
        assert_eq!(operations[search + 4], Op::OVER, "{engine}");
        assert_eq!(operations[search + 5], Op::STR_INDEX, "{engine}");
        assert_eq!(
            context.instructions[search + 5].native_string_index_purpose,
            Some(tcl_bytecode::NativeStringIndexPurpose::ReachedNamespaceUnicode),
            "{engine}"
        );
        assert_eq!(operations[search + 7], Op::STR_EQ, "{engine}");
        assert!(matches!(
            operations[search + 8],
            Op::JUMP_TRUE1 | Op::JUMP_TRUE4
        ));
        assert_eq!(operations[search + 9], Op::STR_RANGE, "{engine}");
        for at in [search, search + 5, search + 7, search + 9] {
            assert_eq!(
                context.instructions[at].native_switch_version,
                Some(version),
                "{engine}"
            );
        }
    }
    // The registered String index compiler owns a different original recipe,
    // including the public C8.4/8.5 hooks without pre-reached Unicode.
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(engine).unwrap();
        let context = emit_source(engine, b"string index $value 1");
        let mut indices = context
            .instructions
            .iter()
            .filter(|item| item.op == Op::STR_INDEX);
        let instruction = indices.next().expect("registered index instruction");
        assert!(indices.next().is_none(), "{engine}");
        assert_eq!(
            instruction.native_switch_version,
            Some(profile.vm_runtime_version),
            "{engine}"
        );
        assert_eq!(
            instruction.native_string_index_purpose,
            Some(tcl_bytecode::NativeStringIndexPurpose::RegisteredInstruction),
            "{engine}"
        );
    }
}
