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
use tcl_runtime_api::CompileService;

#[test]
fn stack_level_hook_emits_the_original_zero_or_one_operand() {
    crate::install_surfaces();
    for (source, expected) in [
        ("return [info level]", tcl_bytecode::Op::INFO_LEVEL_NUM),
        (
            "return [info level [set n 0]]",
            tcl_bytecode::Op::INFO_LEVEL_ARGS,
        ),
        (
            "return [::tcl::info::level 0]",
            tcl_bytecode::Op::INFO_LEVEL_ARGS,
        ),
    ] {
        let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
        let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        let (_native_owner, entry) = crate::test_support::captured_native_entry_with_owner(profile);
        let module = service
            .compile_procedure_with_entry(
                tcl_runtime_api::ProcedureCompileTarget {
                    source,
                    namespace: "::",
                    parameters: &[],
                },
                profile,
                &entry,
                tcl_runtime_api::ProcedureDispatch::Optimised,
            )
            .unwrap();
        assert!(
            module
                .top_level
                .instructions
                .iter()
                .any(|instruction| instruction.op == expected),
            "{source}"
        );
    }
}

#[test]
fn admitted_lappend_result_hooks_preserve_protected_and_value_contexts() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(dialect).unwrap();
        let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        for source in [
            "set a(k) OLD; catch {lappend a(k)} r",
            "set a(k) OLD; return [lappend a(k)]",
            "set a(k) OLD; try {error bad} on error {message options} {lappend a(k)}",
        ] {
            let module = service
                .compile_procedure_for_profile(
                    tcl_runtime_api::ProcedureCompileTarget {
                        source,
                        namespace: "::",
                        parameters: &[],
                    },
                    profile,
                    tcl_runtime_api::ProcedureDispatch::Optimised,
                )
                .unwrap();
            assert_eq!(
                module
                    .top_level
                    .instructions
                    .iter()
                    .any(|instruction| { instruction.op == tcl_bytecode::Op::LAPPEND_LIST_ARRAY }),
                dialect == "tcl9.1",
                "{dialect}: {source}",
            );
        }
    }
}

#[test]
fn private_string_worker_uses_the_logical_selector_without_emitting_it() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
    let entry = crate::test_support::captured_native_entry(profile);
    let source = tcl_runtime_api::SourceImage::native(
        b"set result [::tcl::string::equal {a b} {a b}]".as_slice(),
    );
    let module = service
        .compile_script_bytes_with_entry(
            tcl_runtime_api::ScriptCompileTargetBytes {
                source: &source,
                namespace: &tcl_runtime_api::ByteNamespacePath::root(),
            },
            profile,
            entry.as_entry(),
        )
        .unwrap();
    assert!(
        module
            .top_level
            .instructions
            .iter()
            .any(|instruction| { instruction.op == tcl_bytecode::Op::STR_EQ })
    );
}

#[test]
fn private_array_worker_maps_its_original_local_operand() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
    let (_native_owner, entry) = crate::test_support::captured_native_entry_with_owner(profile);
    let parameters = [];
    let module = service
        .compile_procedure_with_entry(
            tcl_runtime_api::ProcedureCompileTarget {
                source: "return [::tcl::array::exists a]",
                namespace: "::",
                parameters: &parameters,
            },
            profile,
            &entry,
            tcl_runtime_api::ProcedureDispatch::Optimised,
        )
        .unwrap();
    assert!(
        module
            .top_level
            .instructions
            .iter()
            .any(|instruction| { instruction.op == tcl_bytecode::Op::ARRAY_EXISTS_IMM })
    );
    assert!(
        module
            .top_level
            .lvt
            .entries()
            .iter()
            .any(|name| name == "a")
    );
}
