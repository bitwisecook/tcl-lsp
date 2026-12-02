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

//! `native_string_range_compilation` through the core's spec readers.

use crate::native_compilation::NativeCompilerNameEffectSelection;
use crate::native_compilation::NativeWordSelection;
use crate::native_compilation::{
    NativeBodyCompilation, NativeCompilationContext, NativeCompilationFrame,
    NativeCompilationGrammar, NativeCompilationGuard, NativeCompilationMode,
    NativeCompilationSelection, NativeCompilationSpec,
};
use crate::native_compiler_word_projection::NativeCompilerWordOperand;
use crate::native_compiler_words::NativeCompilerWords;
use crate::native_scalar_compilation::NativeScalarScope;
use crate::native_string_range_compilation::*;
use tcl_dialect::TclVersion;

fn original(
    source: &str,
    scope: NativeScalarScope,
    version: TclVersion,
) -> Option<NativeStringRangeInstruction> {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let parsed = tcl_lexer::native_script_words_in(
        tcl_lexer::SourceImage::native(source.as_bytes()),
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
    )
    .unwrap();
    let words = NativeCompilerWords::capture(
        &parsed.commands[0].words,
        dialect.native_string_protocol().unwrap(),
    )
    .unwrap();
    let spec = NativeCompilationSpec {
        grammar: NativeCompilationGrammar::StringRange(scope),
        operation: crate::SemanticOperationId::Invoke,
        body: NativeBodyCompilation::Inherit,
    };
    let context = NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        frame: NativeCompilationFrame::ProcedureCode,
        ..Default::default()
    };
    if !matches!(
        spec.select_native_words(&words, 1, Some(dialect), context),
        NativeCompilationSelection::Inline {
            guard: NativeCompilationGuard::BeforeArguments,
            ..
        }
    ) {
        return None;
    }
    compile_native_string_range(&words, 1, scope, version)
}

#[test]
fn original_c9_range_keeps_immediate_coordinates_and_subject_only() {
    for (source, scope, subject) in [
        (
            "string range $canonical 2 end",
            NativeScalarScope::PublicMember,
            2,
        ),
        (
            "::tcl::string::range $canonical 2 end",
            NativeScalarScope::PrivateOperands,
            1,
        ),
    ] {
        let recipe = original(source, scope, TclVersion::V9_0).unwrap();
        assert_eq!(recipe.operand, NativeCompilerWordOperand::Original(subject));
        let NativeStringRangeOperation::Immediate(range) = recipe.operation else {
            panic!("original STR_RANGE_IMM");
        };
        assert_eq!((range.first.encoded(), range.last.encoded()), (2, -2));
    }
    for source in [
        "string range [side_effect] end+2 end",
        "string range $s end+2 [side_effect]",
        "string range $s 0 -1",
    ] {
        assert_eq!(
            original(source, NativeScalarScope::PublicMember, TclVersion::V9_0)
                .unwrap()
                .operation,
            NativeStringRangeOperation::Empty
        );
    }
}

#[test]
fn non_constant_indices_push_both_original_words_for_str_range() {
    for (source, first, last) in [
        ("string range $s $first end", 3, 4),
        ("string range $s 2 $last", 3, 4),
        ("string range $s bad end", 3, 4),
        ("string range $s 2 bad", 3, 4),
    ] {
        for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
            assert_eq!(
                original(source, NativeScalarScope::PublicMember, version)
                    .unwrap()
                    .operation,
                NativeStringRangeOperation::Indices {
                    first: NativeCompilerWordOperand::Original(first),
                    last: NativeCompilerWordOperand::Original(last),
                },
                "{source}"
            );
        }
    }
    // C8.6 encodes `end+1` as TCL_INDEX_AFTER before reaching the last word.
    assert_eq!(
        original(
            "string range $s end+1 [side_effect]",
            NativeScalarScope::PublicMember,
            TclVersion::V8_6
        )
        .unwrap()
        .operation,
        NativeStringRangeOperation::Empty
    );
}

#[test]
fn arity_expansion_and_other_releases_stay_unavailable() {
    for source in [
        "string range $s 2",
        "string range $s 2 end extra",
        "string ra $s 2 end",
        "string range {*}$args",
    ] {
        assert!(
            original(source, NativeScalarScope::PublicMember, TclVersion::V9_0).is_none(),
            "{source}"
        );
    }
    // C9 on a 64-bit Tcl_Size reports `end+1` as a range error.
    assert_eq!(
        original(
            "string range $s end+1 [side_effect]",
            NativeScalarScope::PublicMember,
            TclVersion::V9_0
        )
        .unwrap()
        .operation,
        NativeStringRangeOperation::Indices {
            first: NativeCompilerWordOperand::Original(3),
            last: NativeCompilerWordOperand::Original(4),
        }
    );
    for version in [TclVersion::V8_4, TclVersion::V8_5] {
        assert!(
            original(
                "string range $s 2 end",
                NativeScalarScope::PublicMember,
                version
            )
            .is_none()
        );
    }
}
#[test]
fn foreign_operation_body_grammar_and_entry_mode_cannot_select_range() {
    let dialect = tcl_native_model::InvocationDialect::for_version(TclVersion::V9_0);
    let source = "string range $s 2 end";
    let parsed = tcl_lexer::native_script_words_in(
        tcl_lexer::SourceImage::native(source.as_bytes()),
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
    )
    .unwrap();
    let words = NativeCompilerWords::capture(
        &parsed.commands[0].words,
        dialect.native_string_protocol().unwrap(),
    )
    .unwrap();
    let spec = NativeCompilationSpec {
        grammar: NativeCompilationGrammar::StringRange(NativeScalarScope::PublicMember),
        operation: crate::SemanticOperationId::Invoke,
        body: NativeBodyCompilation::Inherit,
    };
    let context = NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        ..Default::default()
    };
    for foreign in [
        NativeCompilationSpec {
            operation: crate::SemanticOperationId::Intrinsic(crate::IntrinsicId::StringRange),
            ..spec
        },
        NativeCompilationSpec {
            body: NativeBodyCompilation::Direct,
            ..spec
        },
        NativeCompilationSpec {
            grammar: NativeCompilationGrammar::NoHook,
            ..spec
        },
    ] {
        assert_eq!(
            select_original(
                &words,
                1,
                NativeScalarScope::PublicMember,
                TclVersion::V9_0,
                foreign,
                context
            ),
            NativeCompilationSelection::Unknown
        );
    }
    assert_eq!(
        select_original(
            &words,
            1,
            NativeScalarScope::PublicMember,
            TclVersion::V9_0,
            spec,
            NativeCompilationContext {
                mode: NativeCompilationMode::Direct,
                ..context
            }
        ),
        NativeCompilationSelection::Unknown
    );
    let effects = spec.original_argument_name_effects_in_context(&words, 1, Some(dialect), context);
    assert_eq!(
        effects,
        crate::native_compilation::NativeOriginalCompilerNameEffects::Visits(vec![
            crate::native_control_compilation::NativeControlPreparationStep::Word(
                NativeCompilerWordOperand::Original(2)
            )
        ])
    );
}
