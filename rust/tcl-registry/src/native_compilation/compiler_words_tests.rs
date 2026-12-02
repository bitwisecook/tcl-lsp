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

//! Compile selection over captured compiler words.

use crate::native_compilation::word_selection::NativeWordSelection;
use crate::native_compilation::{
    NativeBodyCompilation, NativeCompilationContext, NativeCompilationFrame,
    NativeCompilationGrammar, NativeCompilationMode, NativeCompilationSelection,
    NativeCompilationSpec,
};
use tcl_dialect::TclVersion;
use tcl_lexer::NativeWord;
use tcl_lexer::{LexerConfig, SourceImage, Span, native_script_words_in};
use tcl_native_model::native_compiler_words::{
    NativeCompiledListRecipe, NativeCompiledListUnavailable, NativeCompilerWords,
};
use tcl_syntax::native_string::NativeStringProtocol;

fn words(source: &[u8]) -> Vec<NativeWord> {
    words_for_version(source, TclVersion::V9_0)
}

fn words_for_version(source: &[u8], version: TclVersion) -> Vec<NativeWord> {
    let image = SourceImage::native(source);
    let end = u32::try_from(image.len()).unwrap();
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    native_script_words_in(
        image,
        Span::new(0, end),
        LexerConfig::from_grammar(profile.grammar),
    )
    .unwrap()
    .commands
    .remove(0)
    .words
}

#[test]
fn shape_only_compiler_accepts_opaque_values_without_granting_other_grammars() {
    let original = words(b"list \xff\0tail");
    let captured =
        NativeCompilerWords::capture(&original, NativeStringProtocol::C(TclVersion::V9_0)).unwrap();
    let context = NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        frame: NativeCompilationFrame::ProcedureCode,
        ..Default::default()
    };
    let spec = NativeCompilationSpec {
        grammar: NativeCompilationGrammar::ArgumentList,
        operation: crate::SemanticOperationId::Intrinsic(crate::IntrinsicId::ListConstruct),
        body: NativeBodyCompilation::Inherit,
    };
    let dialect = Some(tcl_native_model::InvocationDialect::for_version(
        TclVersion::V9_0,
    ));
    assert!(matches!(
        spec.select_native_words(&captured, 1, dialect, context),
        NativeCompilationSelection::Inline { .. }
    ));
    assert_eq!(
        NativeCompilationSpec {
            grammar: NativeCompilationGrammar::Return,
            ..spec
        }
        .select_native_words(&captured, 1, dialect, context),
        NativeCompilationSelection::Unknown
    );
    assert_eq!(
        spec.select_native_words(&captured, 0, dialect, context),
        NativeCompilationSelection::Unknown
    );
    // TclParseCommand flattens a pure-TEXT literal before TclCompileListCmd
    // runs; a member it cannot split leaves EXPAND_WORD, which the generic
    // invocation evaluates.
    for (source, flattened) in [
        (b"list {*}{A B}".as_slice(), true),
        (b"list x {*}{A {B C}} $y".as_slice(), true),
        (br"list {*}{A \x41}".as_slice(), false),
    ] {
        let expanded = words(source);
        let expanded = NativeCompilerWords::capture(&expanded, captured.source_protocol()).unwrap();
        let selected = spec.select_native_words(&expanded, 1, dialect, context);
        if flattened {
            assert!(
                matches!(selected, NativeCompilationSelection::Inline { .. }),
                "{selected:?}"
            );
        } else {
            assert_eq!(selected, NativeCompilationSelection::Generic);
        }
    }
}
#[test]
fn list_recipes_retain_version_frame_and_original_member_values() {
    let spec = NativeCompilationSpec {
        grammar: NativeCompilationGrammar::ArgumentList,
        operation: crate::SemanticOperationId::Intrinsic(crate::IntrinsicId::ListConstruct),
        body: NativeBodyCompilation::Inherit,
    };
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        for source in [b"list".as_slice(), b"list A\xff {}", b"list $x"] {
            let original = words_for_version(source, version);
            let view =
                NativeCompilerWords::capture(&original, NativeStringProtocol::C(version)).unwrap();
            let recipe = view.list_recipe(1, version).unwrap();
            assert_eq!(
                recipe,
                if source == b"list" {
                    NativeCompiledListRecipe::EmptyString
                } else if source == b"list $x" || version <= TclVersion::V8_5 {
                    NativeCompiledListRecipe::DynamicElements { from: 1 }
                } else {
                    NativeCompiledListRecipe::PrivateConstant {
                        members: vec![b"A\xff".to_vec(), vec![]],
                    }
                }
            );
            for frame in [
                NativeCompilationFrame::ScriptCode,
                NativeCompilationFrame::ProcedureCode,
                NativeCompilationFrame::Unknown,
            ] {
                let selected = spec.select_native_words(
                    &view,
                    1,
                    Some(tcl_native_model::InvocationDialect::for_version(version)),
                    NativeCompilationContext {
                        mode: NativeCompilationMode::BytecodeObject,
                        frame,
                        ..Default::default()
                    },
                );
                if version <= TclVersion::V8_5 && frame != NativeCompilationFrame::ProcedureCode {
                    assert_eq!(
                        selected,
                        if frame == NativeCompilationFrame::Unknown {
                            NativeCompilationSelection::Unknown
                        } else {
                            NativeCompilationSelection::Generic
                        }
                    );
                } else {
                    assert!(matches!(
                        selected,
                        NativeCompilationSelection::Inline { .. }
                    ));
                }
            }
        }
    }
    let original = words(b"list {*}{A B}");
    let view =
        NativeCompilerWords::capture(&original, NativeStringProtocol::C(TclVersion::V9_1)).unwrap();
    assert_eq!(
        view.list_recipe(1, TclVersion::V9_1),
        Ok(NativeCompiledListRecipe::PrivateConstant {
            members: vec![b"A".to_vec(), b"B".to_vec()],
        })
    );
    assert_eq!(
        view.list_recipe(0, TclVersion::V9_1),
        Err(NativeCompiledListUnavailable::OperandGeometry)
    );
}
