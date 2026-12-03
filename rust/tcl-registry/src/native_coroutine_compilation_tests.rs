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

//! The coroutine-name compiler through the core's registered-worker selection.

use crate::native_compilation::*;
use crate::native_compiler_words::NativeCompilerWords;
use crate::native_coroutine_compilation::*;
use tcl_dialect::TclVersion;
use tcl_lexer::{LexerConfig, SourceImage, Span, native_script_words_in};
use tcl_native_model::InvocationDialect;

#[test]
fn original_coroutine_name_compiler_keeps_zero_operand_recipe_and_native_decline() {
    // Source proof: naming.info.original-coroutine-name-compiler
    // docs/design/analysis/name-resolution-proofs/info-original-coroutine-name-compiler.md
    // The original hook/zero-worker-operand/opcode source is independent
    // from Native250 public coroutine holder/resumption observations.
    // The source/word receipt does not select an entry protocol.
    // This pure recipe control independently supplies script compilation;
    // no physical procedure frame or reached coroutine is claimed.
    let compilation = NativeCompilationContext {
        mode: crate::native_compilation::NativeCompilationMode::BytecodeObject,
        frame: crate::native_compilation::NativeCompilationFrame::ScriptCode,
        ..NativeCompilationContext::default()
    };
    for version in TclVersion::ALL {
        let dialect =
            InvocationDialect::of_point(tcl_dialect::model::DialectPoint::for_tcl_version(version));
        let profile = crate::native_test_provider::profile(version.dialect_profile_name());
        for (source, operand_from, empty, expansion) in [
            (b"info coroutine".as_slice(), 2, true, false),
            (b"::tcl::info::coroutine".as_slice(), 1, true, false),
            (b"info coroutine extra".as_slice(), 2, false, false),
            (b"info coroutine {*}$extra".as_slice(), 2, false, true),
        ] {
            let parsed = native_script_words_in(
                SourceImage::native(source),
                Span::new(0, u32::try_from(source.len()).unwrap()),
                LexerConfig::from_grammar(profile.grammar),
            )
            .unwrap();
            if version == TclVersion::V8_4 && expansion {
                // Software parser control: this unchanged source has no
                // complete command under the selected C84 word grammar.
                // A fatal tail cannot supply original compiler words.
                assert_eq!(parsed.commands.len(), 0);
                assert_eq!(
                    parsed.fatal_tail.unwrap().cut.message,
                    tcl_lexer::word_parts::EXTRA_AFTER_CLOSE_BRACE,
                );
                continue;
            }
            assert!(parsed.fatal_tail.is_none());
            assert_eq!(parsed.commands.len(), 1);
            let words = NativeCompilerWords::capture(
                &parsed.commands[0].words,
                dialect.native_source_string_protocol().unwrap(),
            )
            .unwrap();
            let spec = crate::native_compilation::NativeCompilationSpec {
                grammar: NativeCompilationGrammar::InfoCoroutine,
                operation: crate::SemanticOperationId::Invoke,
                body: crate::native_compilation::NativeBodyCompilation::Inherit,
            };
            let selected = spec.select_registered_worker_native_words(
                &words,
                operand_from,
                Some(dialect),
                compilation,
            );
            assert_eq!(
                selected,
                if version >= TclVersion::V8_6 && empty {
                    crate::native_compilation::NativeCompilationSelection::Inline {
                        operation: spec.operation,
                        guard: crate::native_compilation::NativeCompilationGuard::BeforeArguments,
                    }
                } else {
                    crate::native_compilation::NativeCompilationSelection::Generic
                }
            );
            if version >= TclVersion::V8_6 {
                assert_eq!(
                    spec.select_registered_worker_native_words(
                        &words,
                        operand_from,
                        Some(dialect),
                        NativeCompilationContext::default(),
                    ),
                    crate::native_compilation::NativeCompilationSelection::Unknown,
                    "original words and a Native point cannot supply the missing entry mode"
                );
            }
            let result = compile_native_coroutine(
                &words,
                operand_from,
                NativeCompilationGrammar::InfoCoroutine,
                dialect,
                compilation,
            );
            if version >= TclVersion::V8_6 && empty {
                assert_eq!(result.unwrap().steps, [NativeCoroutineStep::Name]);
            } else {
                assert_eq!(result, Err(NativeCoroutineCompilationUnavailable::Generic));
            }
        }
    }
}
