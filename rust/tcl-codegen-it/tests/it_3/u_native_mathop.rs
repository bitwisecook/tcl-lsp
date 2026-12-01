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
fn original_comparison_preparation_reaches_nested_words_without_an_inline_hook() {
    crate::install_surfaces();
    // naming.mathop-procedure-source-controls
    // docs/design/analysis/name-resolution-proofs/mathop-procedure-source-controls.md
    // Emission keeps the actual compiler recipe; the unchanged native
    // control separately checks public completion and operand effects.
    let operands = "[::tcl::mathop::<] [::tcl::mathop::< [tick]] [::tcl::mathop::eq [tick]]";
    for engine in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(engine).unwrap();
        let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        let (_owner, entry) = crate::test_support::captured_native_entry_with_owner(profile);
        for source in [
            format!("list {operands}"),
            format!("return [list {operands}]"),
        ] {
            let module = service
                .compile_procedure_with_entry(
                    tcl_runtime_api::ProcedureCompileTarget {
                        source: &source,
                        namespace: "::",
                        parameters: &[],
                    },
                    profile,
                    &entry,
                    tcl_runtime_api::ProcedureDispatch::Optimised,
                )
                .unwrap();
            for original in [
                b"::tcl::mathop::<".as_slice(),
                b"::tcl::mathop::< [tick]".as_slice(),
                b"::tcl::mathop::eq [tick]".as_slice(),
            ] {
                assert!(
                    module.top_level.instructions.iter().any(|instruction| {
                        instruction.native_compiler_selection.is_some()
                            && instruction.source_cmd_text.bytes() == original
                    }),
                    "{engine}/{source}: original compiler selection for {original:?}",
                );
            }
            assert!(
                module
                    .top_level
                    .literals
                    .entries()
                    .iter()
                    .all(|literal| literal.bytes() != b"tick"),
                "{engine}/{source}: the selected comparison recipe has no operand invocation",
            );
        }
    }
}
