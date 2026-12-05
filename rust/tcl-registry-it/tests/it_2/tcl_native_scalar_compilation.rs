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
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
    NativeCompilationSelection,
};
use tcl_registry::native_scalar_compilation::{
    NativeScalarOperation, NativeScalarScope, compile_native_scalar, select_original,
};
use tcl_registry::{SemanticOperationId, native_compiler_words::NativeCompilerWords};

// tcl-lsp-no-smoke-include
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../tcl-registry/tests/data/native_scalar_compilation/cases.rs"
));
fn original_scalar_windows() -> [(TclVersion, &'static str); 5] {
    [
        (
            TclVersion::V8_4,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_scalar_compilation/8.4.20.tsv"
            )),
        ),
        (
            TclVersion::V8_5,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_scalar_compilation/8.5.19.tsv"
            )),
        ),
        (
            TclVersion::V8_6,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_scalar_compilation/8.6.18.tsv"
            )),
        ),
        (
            TclVersion::V9_0,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_scalar_compilation/9.0.4.tsv"
            )),
        ),
        (
            TclVersion::V9_1,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_scalar_compilation/9.1.0.tsv"
            )),
        ),
    ]
}

#[test]
fn original_scalar_recipes_match_seventy_five_native_compiler_windows() {
    crate::install_surfaces();
    // naming.variable.scalar-original-argv-compiler-and-result-windows
    // docs/design/analysis/name-resolution-proofs/variable.scalar-original-argv-compiler-and-result-windows.md
    let registry = tcl_registry::CommandRegistry::build_default();
    let mut windows = 0;
    for (version, table) in original_scalar_windows() {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        for row in table.lines() {
            let fields: Vec<_> = tcl_test_support::fixture::tsv_fields(row).collect();
            let case = fields[0].parse::<usize>().unwrap();
            let source = CASES[case];
            let parsed = tcl_lexer::native_script_words_in(
                tcl_lexer::SourceImage::native(source.as_bytes()),
                tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
            );
            let observed_inline = fields[9]
                .split(',')
                .any(|opcode| matches!(opcode, "streq" | "strlen" | "listlength" | "listLength"));
            windows += 1;
            let Ok(parsed) = parsed else {
                assert!(!observed_inline);
                continue;
            };
            let Some(command) = parsed.commands.first() else {
                assert!(parsed.fatal_tail.is_some());
                assert!(!observed_inline);
                continue;
            };
            let words = NativeCompilerWords::capture(
                &command.words,
                dialect.native_string_protocol().unwrap(),
            )
            .unwrap();
            let operation = if source.starts_with("llength") {
                NativeScalarOperation::ListLength
            } else if matches!(case, 0..=3 | 11 | 14) {
                NativeScalarOperation::StringEqual
            } else {
                NativeScalarOperation::StringLength
            };
            let scope = if operation == NativeScalarOperation::ListLength {
                NativeScalarScope::PrivateOperands
            } else {
                NativeScalarScope::PublicMember
            };
            let semantic = if operation == NativeScalarOperation::ListLength {
                SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::ListLength)
            } else {
                SemanticOperationId::Invoke
            };
            let selected = select_original(&words, 1, operation, scope, version, semantic);
            assert_eq!(
                matches!(selected, NativeCompilationSelection::Inline { .. }),
                observed_inline,
                "{version:?}/{case}"
            );
            if operation == NativeScalarOperation::ListLength {
                let spec = registry
                    .native_compilation_for_registration("llength", dialect)
                    .unwrap();
                let context = NativeCompilationContext {
                    mode: NativeCompilationMode::BytecodeObject,
                    frame: NativeCompilationFrame::ProcedureCode,
                    ..Default::default()
                };
                assert_eq!(
                    spec.select_native_words(&words, 1, Some(dialect), context),
                    selected
                );
                assert_eq!(
                    selected == NativeCompilationSelection::CompileError,
                    version == TclVersion::V8_4 && matches!(case, 8 | 9)
                );
            }
            let recipe = compile_native_scalar(&words, 1, operation, scope, version);
            assert_eq!(recipe.is_some(), observed_inline);
            if let Some(recipe) = recipe {
                assert_eq!(recipe.operands.len(), operation.arity());
            }
        }
    }
    assert_eq!(windows, 75);
}

#[test]
fn original_scalar_coordinates_retain_the_selected_public_member() {
    crate::install_surfaces();
    // Implementation contract: naming.compiler.original-compiler-operand-coordinates
    // docs/design/analysis/name-resolution-proofs/compiler-original-operand-coordinates.md
    // naming.variable.scalar-original-argv-compiler-and-result-windows
    // docs/design/analysis/name-resolution-proofs/variable.scalar-original-argv-compiler-and-result-windows.md
    // Those native windows prove compiler shapes. This test checks the
    // shared coordinate projection from selected metadata onto original words.
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let public = registry.resolve_structured_invocation(
            tcl_registry::InvocationWords::literals("string", &["equal", "a", "a"])
                .with_dialect(dialect),
            dialect.authoring_query(),
        );
        let facts = public.resolved().unwrap().facts();
        let spec = facts.native_compilation.unwrap();
        assert_eq!(facts.argument_offset, 1, "{version:?}");
        assert_eq!(spec.original_operand_from_for_facts(&facts), Some(1));
        let source = b"renamed equal $left $right";
        let parsed = native_script_words_in(
            SourceImage::native(source.as_slice()),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            LexerConfig::from_grammar(dialect.lexer_grammar),
        )
        .unwrap();
        let words = NativeCompilerWords::capture(
            &parsed.commands[0].words,
            dialect.native_string_protocol().unwrap(),
        )
        .unwrap();
        assert!(
            matches!(
                spec.select_native_words(
                    &words,
                    spec.original_operand_from_for_facts(&facts).unwrap(),
                    Some(dialect),
                    NativeCompilationContext {
                        mode: NativeCompilationMode::BytecodeObject,
                        frame: NativeCompilationFrame::ScriptCode,
                        ..Default::default()
                    },
                ),
                NativeCompilationSelection::Inline { .. }
            ),
            "{version:?}"
        );
        let mut missing_member = facts.clone();
        missing_member.argument_offset = 0;
        assert_eq!(spec.original_operand_from_for_facts(&missing_member), None);
        if version >= TclVersion::V8_5 {
            let private = registry
                .native_compilation_for_registration("::tcl::string::equal", dialect)
                .unwrap();
            let private_facts = registry
                .native_registration_invocation_facts(
                    tcl_registry::InvocationWords::literals("::tcl::string::equal", &["a", "a"])
                        .with_dialect(dialect),
                )
                .unwrap();
            assert_eq!(private_facts.argument_offset, 0);
            assert_eq!(
                private.original_operand_from_for_facts(&private_facts),
                Some(1)
            );
        }
    }
}

#[test]
fn scalar_registration_scope_is_not_inferred_from_the_original_head() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let source = b"renamed equal $left $right";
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
        assert!(
            compile_native_scalar(
                &words,
                1,
                NativeScalarOperation::StringEqual,
                NativeScalarScope::PublicMember,
                version
            )
            .is_some()
        );
        assert_eq!(
            compile_native_scalar(
                &words,
                2,
                NativeScalarOperation::StringEqual,
                NativeScalarScope::PrivateOperands,
                version
            )
            .is_some(),
            version >= TclVersion::V8_5
        );
        let original = registry
            .native_compilation_for_original_registration("string", &words, 1, dialect)
            .unwrap();
        assert_eq!(
            original.scalar_compilation().is_some(),
            version == TclVersion::V8_4
        );
        assert!(
            registry
                .native_compilation_for_original_registration("unissued", &words, 1, dialect)
                .is_none()
        );
        let mut unknown = dialect;
        unknown.core_point = None;
        unknown.native_family = None;
        assert!(unknown.native_object_vector_protocol().is_none());
        let spec = registry
            .native_compilation_for_registration("llength", dialect)
            .unwrap();
        assert_eq!(
            spec.select_native_words(
                &words,
                1,
                Some(unknown),
                tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                    ..Default::default()
                }
            ),
            NativeCompilationSelection::Unknown
        );
    }
}
