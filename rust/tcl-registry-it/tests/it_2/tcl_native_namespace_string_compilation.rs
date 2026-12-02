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
use tcl_registry::NativeWordSelection;
use tcl_registry::native_compilation::{
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
    NativeCompilationSelection,
};
use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand;
use tcl_registry::native_compiler_words::NativeCompilerWords;
use tcl_registry::native_instruction_plan::{
    NativeInstructionPlan, native_registered_worker_instruction_plan,
};
use tcl_registry::native_namespace_string_compilation::{
    NativeNamespaceStringOperation, compile_native_namespace_string,
};

#[test]
fn original_namespace_tail_recipe_retains_dynamic_and_counted_operands() {
    crate::install_surfaces();
    // naming.namespace.original-counted-tail-compiler-and-runtime
    // docs/design/analysis/name-resolution-proofs/original-counted-tail-compiler-and-runtime.md
    for (version, engine) in [
        (TclVersion::V8_4, "tcl8.4"),
        (TclVersion::V8_5, "tcl8.5"),
        (TclVersion::V8_6, "tcl8.6"),
        (TclVersion::V9_0, "tcl9.0"),
        (TclVersion::V9_1, "tcl9.1"),
    ] {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let registry = tcl_registry::model::ingress::static_context_for_profile(
            tcl_registry::model::ingress::resolve_environment(engine).unit_profile(),
        )
        .commands();
        let spec = registry
            .get("namespace")
            .unwrap()
            .subcommands
            .iter()
            .find(|member| member.name == "tail")
            .unwrap()
            .native_compilation
            .unwrap();
        if version >= TclVersion::V8_6 {
            assert_eq!(
                registry.native_compilation_for_registration("tcl::namespace::tail", dialect),
                Some(spec)
            );
        }
        let context = NativeCompilationContext {
            mode: NativeCompilationMode::BytecodeObject,
            frame: NativeCompilationFrame::ProcedureCode,
            loop_depth: 0,
            catch_depth: Some(0),
        };
        for source in [
            b"namespace tail $name".as_slice(),
            b"namespace tail {a::\xed\xa0\x80}",
            b"namespace tail {a\0::tail}",
        ] {
            let parsed = tcl_lexer::native_script_words_in(
                tcl_lexer::SourceImage::native(source),
                tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
            )
            .unwrap();
            let words = NativeCompilerWords::capture(
                &parsed.commands[0].words,
                dialect.native_string_protocol().unwrap(),
            )
            .unwrap();
            let selection =
                spec.select_registered_worker_native_words(&words, 2, Some(dialect), context);
            if version < TclVersion::V8_6 {
                assert_eq!(selection, NativeCompilationSelection::Generic);
                continue;
            }
            assert!(matches!(
                selection,
                NativeCompilationSelection::Inline { .. }
            ));
            let NativeInstructionPlan::NamespaceString(recipe) =
                native_registered_worker_instruction_plan(
                    spec, selection, &words, 2, dialect, context,
                )
                .unwrap()
            else {
                panic!("original Tail program");
            };
            assert_eq!(recipe.operand, NativeCompilerWordOperand::Original(2));
            assert_eq!(recipe.operation, NativeNamespaceStringOperation::Tail);
            assert!(
                compile_native_namespace_string(
                    &words,
                    1,
                    NativeNamespaceStringOperation::Tail,
                    version
                )
                .is_none()
            );
        }
    }
}

#[test]
// Native proof: naming.namespace.original-counted-qualifiers-compiler-and-runtime
// docs/design/analysis/name-resolution-proofs/original-counted-qualifiers-compiler-and-runtime.md
fn original_namespace_qualifiers_recipe_retains_dynamic_and_counted_operands() {
    crate::install_surfaces();
    // naming.namespace.original-counted-qualifiers-compiler-and-runtime
    // docs/design/analysis/name-resolution-proofs/original-counted-qualifiers-compiler-and-runtime.md
    for (version, engine) in [
        (TclVersion::V8_4, "tcl8.4"),
        (TclVersion::V8_5, "tcl8.5"),
        (TclVersion::V8_6, "tcl8.6"),
        (TclVersion::V9_0, "tcl9.0"),
        (TclVersion::V9_1, "tcl9.1"),
    ] {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let registry = tcl_registry::model::ingress::static_context_for_profile(
            tcl_registry::model::ingress::resolve_environment(engine).unit_profile(),
        )
        .commands();
        let spec = registry
            .get("namespace")
            .unwrap()
            .subcommands
            .iter()
            .find(|member| member.name == "qualifiers")
            .unwrap()
            .native_compilation
            .unwrap();
        if version >= TclVersion::V8_6 {
            assert_eq!(
                registry.native_compilation_for_registration("tcl::namespace::qualifiers", dialect),
                Some(spec)
            );
        }
        let context = NativeCompilationContext {
            mode: NativeCompilationMode::BytecodeObject,
            frame: NativeCompilationFrame::ProcedureCode,
            loop_depth: 0,
            catch_depth: Some(0),
        };
        for source in [
            b"namespace qualifiers $name".as_slice(),
            b"namespace qualifiers {a::\xed\xa0\x80}",
            b"namespace qualifiers {a\0::qualifiers}",
        ] {
            let parsed = tcl_lexer::native_script_words_in(
                tcl_lexer::SourceImage::native(source),
                tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
            )
            .unwrap();
            let words = NativeCompilerWords::capture(
                &parsed.commands[0].words,
                dialect.native_string_protocol().unwrap(),
            )
            .unwrap();
            let selection =
                spec.select_registered_worker_native_words(&words, 2, Some(dialect), context);
            if version < TclVersion::V8_6 {
                assert_eq!(selection, NativeCompilationSelection::Generic);
                continue;
            }
            assert!(matches!(
                selection,
                NativeCompilationSelection::Inline { .. }
            ));
            let NativeInstructionPlan::NamespaceString(recipe) =
                native_registered_worker_instruction_plan(
                    spec, selection, &words, 2, dialect, context,
                )
                .unwrap()
            else {
                panic!("original Qualifiers program");
            };
            assert_eq!(recipe.operand, NativeCompilerWordOperand::Original(2));
            assert_eq!(recipe.operation, NativeNamespaceStringOperation::Qualifiers);
            assert!(
                compile_native_namespace_string(
                    &words,
                    1,
                    NativeNamespaceStringOperation::Qualifiers,
                    version
                )
                .is_none()
            );
        }
    }
}
