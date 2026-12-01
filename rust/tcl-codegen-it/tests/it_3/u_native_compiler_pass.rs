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
fn original_array_compiler_replays_with_same_local_table_and_discarded_literal_array() {
    crate::install_surfaces();
    use tcl_runtime_api::CompileService;
    for name in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(name).unwrap();
        let (_vm, entry) = crate::test_support::captured_native_entry_with_owner(profile);
        let compiler = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        let parameters = [
            tcl_runtime_api::NameBytes::from("left"),
            tcl_runtime_api::NameBytes::from("right"),
        ];
        let namespace = tcl_runtime_api::ByteNamespacePath::root();
        for (source, locals, passes) in [
            (b"array set a $right".as_slice(), 7, 1),
            (b"array set a $right; missing", 5, 0),
        ] {
            let source = tcl_runtime_api::SourceImage::native(source);
            let module = compiler
                .compile_procedure_bytes_with_entry(
                    tcl_runtime_api::ProcedureCompileTargetBytes {
                        source: &source,
                        parameters: &parameters,
                        namespace: &namespace,
                    },
                    profile,
                    &entry,
                    tcl_runtime_api::ProcedureDispatch::Optimised,
                )
                .unwrap();
            let function = &module.top_level_body;
            assert_eq!(
                function.lvt.native_slot_names().len(),
                locals,
                "{name}: {source:?}"
            );
            assert_eq!(
                function.lvt.native_slot_names()[..3],
                [
                    Some(parameters[0].clone()),
                    Some(parameters[1].clone()),
                    Some(tcl_runtime_api::NameBytes::from("a"))
                ]
            );
            assert!(
                function.lvt.native_slot_names()[3..]
                    .iter()
                    .all(Option::is_none)
            );
            assert_eq!(function.literals.discarded_native_passes().len(), passes);
            assert_eq!(
                function.literals.compiler_replay_environment().is_some(),
                passes != 0
            );
            if passes != 0 {
                assert!(
                    !function
                        .instructions
                        .iter()
                        .any(|instruction| instruction.op == Op::START_CMD)
                );
                assert_ne!(function.native_compiler_prerequisites, [] as [tcl_runtime_api::native_compilation::NativeCompilerSelectionPrerequisite; 0]);
            }
        }
    }
}
