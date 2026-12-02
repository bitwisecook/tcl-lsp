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
use tcl_lexer::{LexerConfig, SourceImage, Span, native_script_words_in};
use tcl_registry::NativeWordSelection;
use tcl_registry::native_compilation::{
    NativeCompilationContext, NativeCompilationGrammar, NativeCompilationMode,
    NativeCompilationSelection,
};
use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand;
use tcl_registry::native_instruction_plan::{NativeInstructionPlan, native_instruction_plan};
use tcl_registry::native_scalar_compilation::{
    NativeScalarInstruction, NativeScalarOperation, NativeScalarScope,
};
use tcl_registry::native_string_is_compilation::{STRING_IS_IMPLEMENTATION, select_original};
use tcl_registry::{SemanticOperationId, native_compiler_words::NativeCompilerWords};
use tcl_syntax::native_string::NativeStringProtocol;

fn words(source: &[u8], version: TclVersion) -> Vec<tcl_lexer::NativeWord> {
    // Keep original source words, not a generated argv spelling.
    // This source-geometry fixture grants no live registration authority.
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    let mut parsed = native_script_words_in(
        SourceImage::native(source),
        Span::new(0, u32::try_from(source.len()).unwrap()),
        LexerConfig::from_grammar(profile.grammar),
    )
    .unwrap();
    parsed.commands.remove(0).words
}

#[test]
fn a_real_private_descriptor_keeps_the_single_original_subject() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let private = registry
            .native_compilation_for_registration("::tcl::string::is", dialect)
            .expect("the actual private StringIs compiler has a descriptor");
        assert_eq!(
            private.grammar,
            NativeCompilationGrammar::StringIsAscii(NativeScalarScope::PrivateOperands)
        );
        assert_eq!(private.compiler_hook_presence(dialect), Some(true));
        let public = registry
            .get("string")
            .unwrap()
            .resolve_subcommand("is")
            .unwrap()
            .native_compilation
            .expect("public member compiler");
        assert_eq!(
            public.implementation_prerequisites(dialect).unwrap(),
            vec![STRING_IS_IMPLEMENTATION]
        );
        let context = NativeCompilationContext {
            mode: NativeCompilationMode::BytecodeObject,
            ..NativeCompilationContext::default()
        };
        for (source, spec, subject) in [
            (b"renamed is ascii $subject".as_slice(), public, 3),
            (b"renamed ascii $subject".as_slice(), private, 2),
        ] {
            let source_words = words(source, version);
            let original =
                NativeCompilerWords::capture(&source_words, NativeStringProtocol::C(version))
                    .unwrap();
            let selection = spec.select_native_words(&original, 1, Some(dialect), context);
            assert_eq!(
                native_instruction_plan(spec, selection, &original, 1, dialect, context),
                Ok(NativeInstructionPlan::Scalar(NativeScalarInstruction {
                    operation: NativeScalarOperation::StringIsAscii,
                    operands: vec![NativeCompilerWordOperand::Original(subject)],
                    literals: vec![None],
                })),
                "{version:?}: {source:?}"
            );
            assert_eq!(
                select_original(
                    &original,
                    0,
                    NativeScalarScope::PrivateOperands,
                    version,
                    SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::StringIs)
                ),
                NativeCompilationSelection::Unknown
            );
        }
    }
    assert!(
        registry
            .native_compilation_for_registration(
                "::tcl::string::not_is",
                tcl_native_model::InvocationDialect::for_version(TclVersion::V9_0)
            )
            .is_none()
    );
    let c85 = tcl_native_model::InvocationDialect::for_version(TclVersion::V8_5);
    assert_eq!(
        registry
            .native_compilation_for_registration("::tcl::string::is", c85)
            .unwrap()
            .compiler_hook_presence(c85),
        Some(false)
    );
}

#[test]
fn old_or_missing_compiler_point_cannot_make_a_native_plan() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let spec = registry
        .get("string")
        .unwrap()
        .resolve_subcommand("is")
        .unwrap()
        .native_compilation
        .unwrap();
    let context = NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        ..NativeCompilationContext::default()
    };
    for version in [TclVersion::V8_4, TclVersion::V8_5] {
        let source_words = words(b"string is ascii $subject", version);
        let original =
            NativeCompilerWords::capture(&source_words, NativeStringProtocol::C(version)).unwrap();
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let selection = spec.select_native_words(&original, 1, Some(dialect), context);
        assert!(!matches!(
            selection,
            NativeCompilationSelection::Inline { .. }
        ));
        assert!(native_instruction_plan(spec, selection, &original, 1, dialect, context).is_err());
    }
    let version = TclVersion::V9_0;
    let source_words = words(b"string is ascii $subject", version);
    let original =
        NativeCompilerWords::capture(&source_words, NativeStringProtocol::C(version)).unwrap();
    assert_eq!(
        spec.select_native_words(&original, 1, None, context),
        NativeCompilationSelection::Unknown
    );
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let selection = spec.select_native_words(&original, 0, Some(dialect), context);
    assert_eq!(selection, NativeCompilationSelection::Unknown);
    assert!(native_instruction_plan(spec, selection, &original, 0, dialect, context).is_err());
}
