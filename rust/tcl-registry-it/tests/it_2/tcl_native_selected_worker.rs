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

use tcl_dialect::TclVersion;
use tcl_native_model::InvocationDialect;
use tcl_registry::CommandRegistry;
use tcl_registry::native_compilation::*;
use tcl_registry::native_compiler_words::NativeCompilerWords;
use tcl_registry::native_instruction_plan::NativeInstructionPlan;
use tcl_registry::native_selected_worker::*;
use tcl_runtime_api::native_compilation::{
    NativeCommandCompiler, NativeCommandImplementation, NativeCompilationBinding,
    NativeCompilerHookPresence,
};

#[test]
fn declined_original_array_worker_keeps_completed_declarations_without_inline_admission() {
    super::install_surfaces();
    // naming.compiler.introspection-source-and-effect-frontiers
    // docs/design/analysis/name-resolution-proofs/compiler-introspection-source-and-effect-frontiers.md
    // Native case17 observes left,right,a despite generic invocation.
    // This separately authored registration fixture checks the shared
    // selector contract; its tokens are not native process observations.
    let registry = CommandRegistry::build_default();
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let dialect = InvocationDialect::for_version(version);
        let source = b"array exists a(k)";
        let parsed = tcl_lexer::native_script_words_in(
            tcl_lexer::SourceImage::native(source.as_slice()),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        )
        .unwrap();
        let words = NativeCompilerWords::capture(
            &parsed.commands[0].words,
            dialect.native_string_protocol().unwrap(),
        )
        .unwrap();
        let mut worker = NativeCompilationBinding {
            slot: tcl_core_types::NativeByteCommandSlot::new(
                tcl_core_types::ByteNamespacePath::root(),
                b"worker".as_slice().into(),
            ),
            namespace_token: 1,
            token: 2,
            implementation_generation: 3,
            implementation: NativeCommandImplementation::Opaque,
            compiler_hook: NativeCompilerHookPresence::Present,
            compiler: Some(NativeCommandCompiler {
                registry_identity: "tcl::array::exists".into(),
                ensemble: None,
            }),
            procedure_header: None,
            has_execution_trace: false,
        };
        let invocation = OriginalSelectedWorkerInvocation {
            words: &words,
            operand_from: 2,
            replacements: &[],
            dialect,
            context: NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ProcedureCode,
                loop_depth: 0,
                catch_depth: Some(0),
            },
        };
        let OriginalSelectedWorkerCompilation::Operation {
            selection, plan, ..
        } = compile_original_selected_worker(&registry, &worker, invocation)
        else {
            panic!("{version:?}: declined worker must retain preparation");
        };
        assert_eq!(selection, NativeCompilationSelection::Generic);
        let NativeInstructionPlan::Array(prepared) = *plan else {
            panic!("original Array prefix");
        };
        assert_eq!(prepared.declarations, vec![b"a".to_vec()]);
        assert!(
            prepared.instruction.is_none(),
            "decline cannot acquire an inline instruction"
        );
        worker.compiler_hook = NativeCompilerHookPresence::Unknown;
        assert_eq!(
            compile_original_selected_worker(&registry, &worker, invocation),
            OriginalSelectedWorkerCompilation::Unavailable
        );
        worker.compiler_hook = NativeCompilerHookPresence::Present;
        worker.has_execution_trace = true;
        assert_eq!(
            compile_original_selected_worker(&registry, &worker, invocation),
            OriginalSelectedWorkerCompilation::PublicGeneric,
            "an observer veto occurs before preparation"
        );
    }
}
